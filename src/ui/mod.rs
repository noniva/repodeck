pub mod dock_icon;
pub mod explorer_pane;
pub mod history_pane;
pub mod i18n;
pub mod icons;
pub mod macos_ime;
pub mod sidebar;
pub mod theme;
pub mod workbench;

use crate::explorer::{file_mtime, load_preview, save_file, PreviewContent};
use crate::history::{compact_tab_title, load_project_chat_history, ChatHistoryEntry};
use crate::media::{
    extract_video_frame, load_color_image, load_icon_thumbnail, render_pdf_page, MediaPlayer,
    ModelViewerState, PdfPageRender, PdfViewState,
};
use crate::projects::{
    load_project_switcher_meta, scan_workspace, spawn_git_refresh, GitBadge, ProjectIcon,
};
use crate::state::{
    AppSettings, GlowAnimationMode, ProjectRecord, SavedTerminal, SessionSnapshot, StateStore,
    DEFAULT_AGENTS,
};
use crate::terminal::{DockStatus, ProjectRunState, TerminalManager};
use crate::ui::dock_icon::{
    apply_dock_status_frame, collect_attention_events, request_dock_attention_critical,
};
use crate::ui::explorer_pane::{remap_path, ExplorerAction, ExplorerState};
use crate::ui::history_pane::{show_history_pane, HistoryAction};
use crate::ui::i18n::{tr, TextKey};
use crate::ui::icons::{draw_brand_logo, Icon};
use crate::ui::sidebar::{show_sidebar, ProjectMetaView, SidebarAction};
use crate::ui::theme::{
    apply_glass_visuals, apply_theme_and_fonts, font_semibold, glass_border, glass_fill,
    paint_ambient_backdrop, paint_gloss_overlay, paint_gradient_cta, ACCENT_CYAN, INK_MUTED,
    INK_PRIMARY, INK_SECONDARY, PANEL_GUTTER, PANEL_HALF_GUTTER, RADIUS_CONTROL, RADIUS_PANEL,
    RADIUS_WINDOW, STATUS_ROSE,
};
use crate::ui::workbench::{
    append_pasted_bytes, collapse_thai_sara_am, expand_thai_sara_am, Pane, WorkbenchBehavior,
};
use crate::web_preview::{
    file_url_to_path, format_picked_element_for_terminal, normalize_preview_url, NativeWebView,
    PickedElement, WebPreviewEvent, WebPreviewState,
};
use egui::{Color32, CornerRadius, RichText, Stroke};
use egui_commonmark::CommonMarkCache;
use egui_tiles::{Tiles, Tree};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

const GIT_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SideTab {
    Projects,
    Files,
    History,
}

pub struct RepoDeckApp {
    store: StateStore,
    settings: AppSettings,
    projects: Vec<ProjectRecord>,
    selected_id: Option<i64>,
    active_side_tab: SideTab,
    search: String,
    git_badges: HashMap<i64, GitBadge>,
    project_metas: HashMap<i64, ProjectMetaView>,
    git_rx: Option<mpsc::Receiver<(i64, Option<GitBadge>)>>,
    last_git_refresh: Instant,
    history_search: String,
    history_agent_filter: Option<String>,
    history_entries: Vec<ChatHistoryEntry>,
    history_project_id: Option<i64>,
    history_rx: Option<mpsc::Receiver<(i64, Vec<ChatHistoryEntry>)>>,
    history_loading: bool,
    explorer: ExplorerState,
    preview_path: Option<PathBuf>,
    preview: Option<PreviewContent>,
    preview_mtime: Option<SystemTime>,
    pinned_previews: Vec<PathBuf>,
    editing_preview: bool,
    editor_buffer: String,
    editor_dirty: bool,
    last_mtime_check: Instant,
    md_cache: CommonMarkCache,
    preview_texture: Option<egui::TextureHandle>,
    preview_media_error: Option<String>,
    media_player: MediaPlayer,
    model_viewer: ModelViewerState,
    pdf_viewer: PdfViewState,
    web_preview: WebPreviewState,
    native_webview: Option<NativeWebView>,
    terminals: TerminalManager,
    focused_terminal: Option<u64>,
    pending_terminals: Vec<SavedTerminal>,
    renaming_tab: Option<(u64, String)>,
    rename_needs_focus: bool,
    dragging_tab: Option<u64>,
    last_scrolled_tab: Option<u64>,
    video_frame_rx: Option<std::sync::mpsc::Receiver<VideoFrameResult>>,
    pdf_frame_rx: Option<std::sync::mpsc::Receiver<PdfFrameResult>>,
    armed_action: Option<ArmedAction>,
    v_press_state: PasteKeyState,
    tile_tree: Tree<Pane>,
    preview_docked_in_terminal: bool,
    docked_preview_active: bool,
    pre_expand_term_w: Option<f32>,
    layout_dirty: bool,
    last_layout_change: Option<Instant>,
    last_dock_status: DockStatus,
    dock_anim_step: usize,
    last_dock_anim_tick: Instant,
    last_project_run_states: HashMap<i64, ProjectRunState>,
    unseen_done_projects: HashSet<i64>,
    status_note: Option<String>,
}

impl RepoDeckApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme_and_fonts(&cc.egui_ctx);
        let store = StateStore::open_default().expect("failed to initialize RepoDeck SQLite DB");
        let settings = store.get_settings().unwrap_or_default();
        let pre_expand_term_w = settings.terminal_width;
        apply_glass_visuals(&cc.egui_ctx, settings.glass_opacity, settings.glass_gloss);
        let projects = store.list_projects().unwrap_or_default();
        let snapshot = store.load_session_snapshot().unwrap_or_default();
        let selected_id = snapshot
            .selected_project_id
            .filter(|id| projects.iter().any(|p| p.id == *id))
            .or_else(|| projects.first().map(|p| p.id));

        let mut explorer = ExplorerState::default();
        if let Some(proj) = selected_id
            .and_then(|id| projects.iter().find(|p| p.id == id))
            .filter(|p| p.path.exists())
        {
            explorer.set_root(Some(proj.path.clone()));
        }

        let mut tiles = Tiles::default();
        let preview_tile = tiles.insert_pane(Pane::FilePreview);
        let tile_tree = Tree::new("repodeck_workbench", preview_tile, tiles);

        let mut app = Self {
            store,
            settings,
            projects,
            selected_id,
            active_side_tab: SideTab::Projects,
            search: String::new(),
            git_badges: HashMap::new(),
            project_metas: HashMap::new(),
            git_rx: None,
            last_git_refresh: Instant::now(),
            history_search: String::new(),
            history_agent_filter: None,
            history_entries: Vec::new(),
            history_project_id: None,
            history_rx: None,
            history_loading: false,
            explorer,
            preview_path: None,
            preview: None,
            preview_mtime: None,
            pinned_previews: Vec::new(),
            editing_preview: false,
            editor_buffer: String::new(),
            editor_dirty: false,
            last_mtime_check: Instant::now(),
            md_cache: CommonMarkCache::default(),
            preview_texture: None,
            preview_media_error: None,
            media_player: MediaPlayer::default(),
            model_viewer: ModelViewerState::default(),
            pdf_viewer: PdfViewState::default(),
            web_preview: WebPreviewState::default(),
            native_webview: None,
            terminals: TerminalManager::default(),
            focused_terminal: None,
            pending_terminals: Vec::new(),
            renaming_tab: None,
            rename_needs_focus: false,
            dragging_tab: None,
            last_scrolled_tab: None,
            video_frame_rx: None,
            pdf_frame_rx: None,
            armed_action: None,
            v_press_state: PasteKeyState::default(),
            tile_tree,
            preview_docked_in_terminal: false,
            docked_preview_active: false,
            pre_expand_term_w,
            layout_dirty: false,
            last_layout_change: None,
            last_dock_status: DockStatus::None,
            dock_anim_step: 0,
            last_dock_anim_tick: Instant::now(),
            last_project_run_states: HashMap::new(),
            unseen_done_projects: HashSet::new(),
            status_note: None,
        };
        app.refresh_project_metas(&cc.egui_ctx);
        app.trigger_git_refresh(cc.egui_ctx.clone());
        // Restore only this project's remembered preview file; never auto-open a file if none was saved.
        app.restore_selected_project_preview(&cc.egui_ctx);

        // Keep all saved terminal tabs pending until the user clicks each project,
        // so restart never spawns background PTYs or marks unclicked projects as Running.
        app.pending_terminals = snapshot.terminals;
        app.persist_session();
        app
    }

    fn persist_session(&self) {
        let terminals = self
            .terminals
            .sessions
            .iter()
            .map(|s| SavedTerminal {
                project_id: s.project_id,
                agent_id: s.agent_id.clone(),
                is_focused: self.focused_terminal == Some(s.id),
                session_id: s.external_session_id.clone(),
                title: s.custom_title.clone(),
            })
            .chain(self.pending_terminals.iter().cloned())
            .collect();
        let snap = SessionSnapshot {
            selected_project_id: self.selected_id,
            last_preview_path: self.preview_path.clone(),
            terminals,
        };
        let _ = self.store.save_session_snapshot(&snap);
    }

    fn reload_projects(&mut self, ctx: &egui::Context) {
        self.projects = self.store.list_projects().unwrap_or_default();
        if self.selected_id.is_none()
            || !self.projects.iter().any(|p| Some(p.id) == self.selected_id)
        {
            self.selected_id = self.projects.first().map(|p| p.id);
            let root = self
                .selected_project()
                .filter(|p| p.path.exists())
                .map(|p| p.path.clone());
            self.explorer.set_root(root);
            if !self.editor_dirty {
                self.restore_selected_project_preview(ctx);
            }
        }
        self.refresh_project_metas(ctx);
        self.trigger_git_refresh(ctx.clone());
    }

    fn refresh_project_metas(&mut self, ctx: &egui::Context) {
        let mut metas = HashMap::new();
        for proj in &self.projects {
            if !proj.path.exists() {
                continue;
            }
            if let Some(meta) = load_project_switcher_meta(&proj.path) {
                let texture = match &meta.icon {
                    Some(ProjectIcon::LocalImage(icon_path)) => {
                        load_icon_thumbnail(icon_path).map(|img| {
                            ctx.load_texture(
                                format!("proj_icon_{}", proj.id),
                                img,
                                egui::TextureOptions::LINEAR,
                            )
                        })
                    }
                    _ => None,
                };
                metas.insert(proj.id, ProjectMetaView { meta, texture });
            }
        }
        self.project_metas = metas;
    }

    fn selected_project(&self) -> Option<&ProjectRecord> {
        let id = self.selected_id?;
        self.projects.iter().find(|p| p.id == id)
    }

    fn trigger_git_refresh(&mut self, ctx: egui::Context) {
        self.last_git_refresh = Instant::now();
        let targets: Vec<(i64, PathBuf)> = self
            .projects
            .iter()
            .filter(|p| p.path.exists())
            .map(|p| (p.id, p.path.clone()))
            .collect();
        if !targets.is_empty() {
            self.git_rx = Some(spawn_git_refresh(targets, ctx));
        }
    }

    fn open_preview(&mut self, path: PathBuf, ctx: &egui::Context) {
        if self.editor_dirty && self.preview_path.as_deref() != Some(path.as_path()) {
            self.status_note = Some(self.unsaved_note());
            return;
        }
        self.web_preview.active = false;
        self.web_preview.picking = false;
        self.armed_action = None;
        let loaded = load_preview(&path);
        self.preview_texture = None;
        self.preview_media_error = None;
        match &loaded {
            PreviewContent::Text { text, .. } | PreviewContent::Markdown { text, .. } => {
                self.media_player.stop();
                self.editor_buffer = expand_thai_sara_am(text);
            }
            PreviewContent::Image { path, .. } => {
                self.media_player.stop();
                self.editing_preview = false;
                self.editor_buffer.clear();
                match load_color_image(path) {
                    Ok(img) => {
                        self.preview_texture = Some(ctx.load_texture(
                            path.to_string_lossy().to_string(),
                            img,
                            egui::TextureOptions::LINEAR,
                        ));
                    }
                    Err(err) => self.preview_media_error = Some(err),
                }
            }
            PreviewContent::Audio { path, .. } => {
                self.editing_preview = false;
                self.editor_buffer.clear();
                self.media_player.load(path.clone());
            }
            PreviewContent::Video { path, .. } => {
                self.editing_preview = false;
                self.editor_buffer.clear();
                self.media_player.set_context(ctx.clone());
                self.media_player.load_video(path.clone());
                self.refresh_video_texture(path, 0.0, ctx);
            }
            PreviewContent::Model3d { .. } => {
                self.media_player.stop();
                self.editing_preview = false;
                self.editor_buffer.clear();
                self.model_viewer.path = None;
            }
            PreviewContent::Pdf { path, .. } => {
                self.media_player.stop();
                self.editing_preview = false;
                self.editor_buffer.clear();
                self.pdf_viewer = PdfViewState::default();
                self.refresh_pdf_texture(path, 1, ctx);
            }
            _ => {
                self.media_player.stop();
                self.editing_preview = false;
                self.editor_buffer.clear();
            }
        }
        self.editor_dirty = false;
        self.preview_mtime = file_mtime(&path);
        self.preview_path = Some(path.clone());
        self.preview = Some(loaded);
        self.set_selected_project_preview(Some(&path));
        self.persist_session();
        ctx.request_repaint();
    }

    fn set_selected_project_preview(&mut self, path: Option<&std::path::Path>) {
        if let Some(id) = self.selected_id {
            if let Some(proj) = self.projects.iter_mut().find(|p| p.id == id) {
                proj.last_preview_path = path.map(|p| p.to_path_buf());
            }
            let _ = self.store.set_project_preview_path(id, path);
        }
    }

    fn clear_preview_state(&mut self) {
        self.armed_action = None;
        self.status_note = None;
        self.media_player.stop();
        self.preview_path = None;
        self.preview = None;
        self.preview_mtime = None;
        self.preview_texture = None;
        self.preview_media_error = None;
        self.pdf_viewer = PdfViewState::default();
        self.pdf_frame_rx = None;
        self.editing_preview = false;
        self.editor_buffer.clear();
        self.editor_dirty = false;
        self.explorer.selected_file = None;
    }

    fn restore_selected_project_preview(&mut self, ctx: &egui::Context) {
        self.pinned_previews = self
            .selected_id
            .and_then(|id| self.store.load_pinned_preview_paths(id).ok())
            .unwrap_or_default()
            .into_iter()
            .filter(|p| p.is_file())
            .collect();
        let saved = self
            .selected_project()
            .and_then(|p| p.last_preview_path.clone())
            .filter(|p| p.is_file())
            .or_else(|| self.pinned_previews.first().cloned());
        if let Some(file) = saved {
            self.open_preview(file, ctx);
        } else {
            self.clear_preview_state();
        }
    }

    fn toggle_pin_preview(&mut self, path: PathBuf) {
        if let Some(pos) = self.pinned_previews.iter().position(|p| p == &path) {
            self.pinned_previews.remove(pos);
        } else {
            self.pinned_previews.push(path);
        }
        if let Some(id) = self.selected_id {
            let _ = self
                .store
                .save_pinned_preview_paths(id, &self.pinned_previews);
        }
    }

    fn close_preview_tab(&mut self, path: PathBuf, ctx: &egui::Context) {
        let is_active = self.preview_path.as_deref() == Some(path.as_path());
        if is_active && self.editor_dirty && self.armed_action != Some(ArmedAction::DiscardOnClose)
        {
            self.armed_action = Some(ArmedAction::DiscardOnClose);
            self.status_note = Some(self.unsaved_note());
            return;
        }
        if let Some(pos) = self.pinned_previews.iter().position(|p| p == &path) {
            self.pinned_previews.remove(pos);
            if let Some(id) = self.selected_id {
                let _ = self
                    .store
                    .save_pinned_preview_paths(id, &self.pinned_previews);
            }
        }
        if is_active {
            if let Some(next_path) = self.pinned_previews.last().cloned() {
                self.editor_dirty = false;
                self.open_preview(next_path, ctx);
            } else {
                self.clear_preview_state();
                self.set_selected_project_preview(None);
                self.persist_session();
            }
        }
    }

    fn unsaved_note(&self) -> String {
        match self.settings.locale {
            crate::state::Locale::Th => {
                "ไฟล์ยังไม่ได้บันทึก กด Save ก่อน (หรือกดปิดอีกครั้งเพื่อทิ้งการแก้ไข)".into()
            }
            crate::state::Locale::En => {
                "Unsaved changes: press Save first (or Close again to discard)".into()
            }
        }
    }

    fn close_preview(&mut self, ctx: &egui::Context) {
        if let Some(active) = self.preview_path.clone() {
            self.close_preview_tab(active, ctx);
        } else {
            self.clear_preview_state();
            self.set_selected_project_preview(None);
            self.persist_session();
        }
    }

    fn refresh_pdf_texture(&mut self, path: &std::path::Path, page: usize, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let path = path.to_path_buf();
        let ctx = ctx.clone();
        self.pdf_viewer.page = page;
        self.preview_media_error = None;
        std::thread::spawn(move || {
            let res = render_pdf_page(&path, page, 1400);
            let _ = tx.send((path, page, res));
            ctx.request_repaint();
        });
        self.pdf_frame_rx = Some(rx);
    }

    fn poll_pdf_frame(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.pdf_frame_rx else {
            return;
        };
        let Ok((path, _req_page, res)) = rx.try_recv() else {
            return;
        };
        self.pdf_frame_rx = None;
        if self.preview_path.as_deref() != Some(path.as_path()) {
            return;
        }
        match res {
            Ok(rendered) => {
                self.pdf_viewer.page = rendered.page;
                self.pdf_viewer.page_count = rendered.page_count;
                if let Some(tex) = &mut self.preview_texture {
                    tex.set(rendered.image, egui::TextureOptions::LINEAR);
                } else {
                    self.preview_texture = Some(ctx.load_texture(
                        "repodeck_pdf_page",
                        rendered.image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                self.preview_media_error = None;
            }
            Err(err) => {
                self.preview_texture = None;
                self.preview_media_error = Some(err);
            }
        }
    }

    fn refresh_video_texture(&mut self, path: &std::path::Path, at_secs: f64, ctx: &egui::Context) {
        // ffmpeg takes 100s of ms: run it off the UI thread, one frame in flight at a time.
        if self.video_frame_rx.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let path = path.to_path_buf();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = extract_video_frame(&path, at_secs);
            let _ = tx.send((path, res));
            ctx.request_repaint();
        });
        self.video_frame_rx = Some(rx);
    }

    fn poll_video_frame(&mut self, ctx: &egui::Context) {
        if let Some(img) = self.media_player.take_latest_video_frame() {
            if let Some(tex) = &mut self.preview_texture {
                tex.set(img, egui::TextureOptions::LINEAR);
            } else {
                self.preview_texture = Some(ctx.load_texture(
                    "repodeck_video_frame",
                    img,
                    egui::TextureOptions::LINEAR,
                ));
            }
            self.preview_media_error = None;
        }
        let Some(rx) = &self.video_frame_rx else {
            return;
        };
        let Ok((path, res)) = rx.try_recv() else {
            return;
        };
        self.video_frame_rx = None;
        if self.preview_path.as_deref() != Some(path.as_path()) {
            // Stale frame from a previous video: fetch one for the video now open.
            if let Some(PreviewContent::Video { path: cur, .. }) = &self.preview {
                let cur = cur.clone();
                let pos = self.media_player.current_position();
                self.refresh_video_texture(&cur, pos, ctx);
            }
            return;
        }
        match res {
            Ok(img) => {
                if let Some(tex) = &mut self.preview_texture {
                    tex.set(img, egui::TextureOptions::LINEAR);
                } else {
                    self.preview_texture = Some(ctx.load_texture(
                        "repodeck_video_frame",
                        img,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                self.preview_media_error = None;
            }
            Err(err) => {
                self.preview_media_error = Some(err);
            }
        }
    }

    fn save_preview(&mut self) {
        let Some(path) = self.preview_path.clone() else {
            return;
        };
        // Refuse to clobber edits made on disk (e.g. by an AI agent) since we loaded; Save again forces.
        if file_mtime(&path) != self.preview_mtime
            && self.armed_action != Some(ArmedAction::OverwriteOnSave)
        {
            self.armed_action = Some(ArmedAction::OverwriteOnSave);
            self.status_note = Some(match self.settings.locale {
                crate::state::Locale::Th => {
                    "ไฟล์ถูกแก้จากภายนอก กด Save อีกครั้งเพื่อเขียนทับ หรือ Reload เพื่อโหลดใหม่".into()
                }
                crate::state::Locale::En => {
                    "File changed on disk: Save again to overwrite, or Reload".into()
                }
            });
            return;
        }
        self.armed_action = None;
        match save_file(&path, &collapse_thai_sara_am(&self.editor_buffer)) {
            Ok(mtime) => {
                self.preview_mtime = mtime;
                self.editor_dirty = false;
                self.preview = Some(load_preview(&path));
                self.status_note = None;
            }
            Err(err) => {
                self.status_note = Some(err.to_string());
            }
        }
    }

    fn restore_pending_terminals_for_project(
        &mut self,
        ctx: &egui::Context,
        project_id: i64,
    ) -> bool {
        let Some(proj) = self
            .projects
            .iter()
            .find(|p| p.id == project_id && p.path.exists())
            .cloned()
        else {
            return false;
        };
        let saved_list = take_pending_terminals_for_project(&mut self.pending_terminals, project_id);
        if saved_list.is_empty() {
            return false;
        }
        let mut restored_focus = None;
        // Agents without explicit session IDs (codex/gemini) resume "last"; only the first tab per
        // project+agent resumes, the rest start fresh so tabs don't all reopen the same session.
        let mut resumed_last: HashSet<(i64, String)> = HashSet::new();
        for saved in &saved_list {
            let resume = saved.session_id.is_some()
                || resumed_last.insert((proj.id, saved.agent_id.clone()));
            match self.terminals.spawn_session_with_resume(
                proj.id,
                &proj.name,
                &proj.path,
                &saved.agent_id,
                resume,
                saved.session_id.as_deref(),
                Some(ctx.clone()),
            ) {
                Ok(sid) => {
                    if let Some(sess) = self.terminals.get_mut(sid) {
                        sess.custom_title = saved.title.clone();
                    }
                    if saved.is_focused || restored_focus.is_none() {
                        restored_focus = Some(sid);
                    }
                    self.status_note = None;
                }
                Err(err) => {
                    self.status_note = Some(err.to_string());
                }
            }
        }
        if let Some(sid) = restored_focus {
            self.focused_terminal = Some(sid);
        }
        self.persist_session();
        true
    }

    fn spawn_ai_terminal(&mut self, ctx: &egui::Context) {
        self.spawn_ai_terminal_with_agent(ctx, None, false);
    }

    fn spawn_ai_terminal_with_resume(&mut self, ctx: &egui::Context, resume: bool) {
        self.spawn_ai_terminal_with_agent(ctx, None, resume);
    }

    fn spawn_ai_terminal_with_agent(
        &mut self,
        ctx: &egui::Context,
        agent_override: Option<&str>,
        resume: bool,
    ) {
        let Some(proj) = self.selected_project().cloned() else {
            return;
        };
        if !proj.path.exists() {
            return;
        }
        let agent = agent_override
            .or(proj.default_agent.as_deref())
            .unwrap_or(&self.settings.default_agent);
        match self.terminals.spawn_session_with_resume(
            proj.id,
            &proj.name,
            &proj.path,
            agent,
            resume,
            None,
            Some(ctx.clone()),
        ) {
            Ok(session_id) => {
                self.focused_terminal = Some(session_id);
                self.status_note = None;
                self.persist_session();
            }
            Err(err) => {
                self.status_note = Some(err.to_string());
            }
        }
    }

    fn close_terminal(&mut self, session_id: u64) {
        self.terminals.close(session_id);
        remove_terminal_tile(&mut self.tile_tree, session_id);
        if self
            .renaming_tab
            .as_ref()
            .is_some_and(|(rid, _)| *rid == session_id)
        {
            self.renaming_tab = None;
        }
        if self.dragging_tab == Some(session_id) {
            self.dragging_tab = None;
        }
        if self.focused_terminal == Some(session_id) {
            self.focused_terminal = active_terminal_for_project(
                self.terminals.sessions.iter().map(|s| (s.id, s.project_id)),
                self.selected_id,
                None,
            );
        }
        self.persist_session();
    }

    fn trigger_history_refresh(&mut self, ctx: egui::Context) {
        let Some(proj) = self.selected_project().cloned() else {
            self.history_entries.clear();
            self.history_project_id = None;
            self.history_rx = None;
            self.history_loading = false;
            return;
        };
        let pid = proj.id;
        let path = proj.path;
        self.history_project_id = Some(pid);
        self.history_loading = true;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let entries = load_project_chat_history(&path);
            let _ = tx.send((pid, entries));
            ctx.request_repaint();
        });
        self.history_rx = Some(rx);
    }

    fn poll_history_rx(&mut self) {
        let Some(rx) = &self.history_rx else {
            return;
        };
        match rx.try_recv() {
            Ok((pid, entries)) => {
                self.history_rx = None;
                self.history_loading = false;
                if self.selected_id == Some(pid) {
                    self.history_entries = entries;
                }
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.history_rx = None;
                self.history_loading = false;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }
    }

    fn open_history_session(&mut self, entry: ChatHistoryEntry, ctx: &egui::Context) {
        let Some(proj) = self.selected_project().cloned() else {
            return;
        };
        if !proj.path.exists() {
            return;
        }
        let existing = self
            .terminals
            .sessions
            .iter()
            .find(|s| {
                s.project_id == proj.id
                    && s.agent_id == entry.agent_id
                    && s.external_session_id.as_deref() == Some(entry.session_id.as_str())
            })
            .map(|s| (s.id, s.alive));
        if let Some((sid, true)) = existing {
            self.focused_terminal = Some(sid);
            self.docked_preview_active = false;
            if let Some(sess) = self.terminals.get_mut(sid) {
                sess.has_unread_output = false;
            }
            self.persist_session();
            return;
        }
        if let Some((sid, false)) = existing {
            self.close_terminal(sid);
        }
        self.pending_terminals.retain(|t| {
            !(t.project_id == proj.id
                && t.agent_id == entry.agent_id
                && t.session_id.as_deref() == Some(entry.session_id.as_str()))
        });
        match self.terminals.spawn_session_with_resume(
            proj.id,
            &proj.name,
            &proj.path,
            &entry.agent_id,
            true,
            Some(&entry.session_id),
            Some(ctx.clone()),
        ) {
            Ok(sid) => {
                if !entry.title.trim().is_empty() {
                    if let Some(sess) = self.terminals.get_mut(sid) {
                        sess.custom_title = Some(compact_tab_title(&entry.title));
                    }
                }
                self.focused_terminal = Some(sid);
                self.docked_preview_active = false;
                self.status_note = None;
                self.persist_session();
            }
            Err(err) => {
                self.status_note = Some(err.to_string());
            }
        }
    }

    fn send_picked_element_to_terminal(&mut self, el: &PickedElement, ctx: &egui::Context) {
        let text = format_picked_element_for_terminal(el);
        let target_sid = self
            .focused_terminal
            .filter(|&sid| {
                self.terminals
                    .get(sid)
                    .is_some_and(|s| s.alive && Some(s.project_id) == self.selected_id)
            })
            .or_else(|| {
                self.terminals
                    .sessions
                    .iter()
                    .rev()
                    .find(|s| s.alive && Some(s.project_id) == self.selected_id)
                    .map(|s| s.id)
            });
        if let Some(sid) = target_sid {
            if let Some(sess) = self.terminals.get_mut(sid) {
                let bracketed = sess.parser.screen().bracketed_paste();
                let mut outbound = Vec::new();
                append_pasted_bytes(&mut outbound, &text, bracketed);
                if sess.parser.screen().scrollback() > 0 {
                    sess.parser.screen_mut().set_scrollback(0);
                }
                let _ = sess.write_bytes(&outbound);
                sess.has_unread_output = false;
            }
            self.focused_terminal = Some(sid);
            self.docked_preview_active = false;
            ctx.memory_mut(|m| {
                if let Some(focused) = m.focused() {
                    m.surrender_focus(focused);
                }
            });
            self.status_note = None;
        } else {
            ctx.copy_text(text);
            self.status_note = Some(match self.settings.locale {
                crate::state::Locale::Th => {
                    "ยังไม่มี Terminal เปิดอยู่ คัดลอก element ลง clipboard แล้ว".into()
                }
                crate::state::Locale::En => {
                    "No live terminal; copied picked element to clipboard".into()
                }
            });
        }
    }

    fn sync_web_preview(&mut self, ctx: &egui::Context) {
        if self.web_preview.req_close {
            self.web_preview.req_close = false;
            self.web_preview.active = false;
            self.web_preview.picking = false;
            self.web_preview.req_navigate = None;
            self.web_preview.req_reload = false;
            self.web_preview.req_back = false;
            self.web_preview.req_forward = false;
            self.web_preview.req_toggle_pick = false;
            self.native_webview = None;
            return;
        }

        let project_root = self.selected_project().map(|p| p.path.clone());

        if self.web_preview.active && self.native_webview.is_none() && self.web_preview.error.is_none()
        {
            match NativeWebView::new(ctx.clone()) {
                Ok(wv) => {
                    if self.web_preview.req_navigate.is_none() {
                        if let Some(url) = normalize_preview_url(&self.web_preview.url_input) {
                            self.web_preview.url_input = url.clone();
                            self.web_preview.current_url = url.clone();
                            self.web_preview.file_mtime =
                                file_url_to_path(&url).and_then(|p| file_mtime(&p));
                            if let Err(err) = wv.navigate(&url, project_root.as_deref()) {
                                self.web_preview.error = Some(err);
                            }
                        }
                    }
                    self.native_webview = Some(wv);
                }
                Err(err) => {
                    self.web_preview.error = Some(err);
                }
            }
        }

        if let Some(raw_url) = self.web_preview.req_navigate.take() {
            self.web_preview.picking = false;
            if let Some(url) = normalize_preview_url(&raw_url) {
                self.web_preview.url_input = url.clone();
                self.web_preview.current_url = url.clone();
                self.web_preview.file_mtime = file_url_to_path(&url).and_then(|p| file_mtime(&p));
                self.web_preview.error = None;
                if let Some(wv) = &self.native_webview {
                    if let Err(err) = wv.navigate(&url, project_root.as_deref()) {
                        self.web_preview.error = Some(err);
                    }
                }
            } else {
                self.web_preview.error = Some(format!("Invalid or blocked URL: {raw_url}"));
            }
        }

        let mut picked_elements = Vec::new();
        let mut picker_cancelled = false;
        let url_focused = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| id == egui::Id::new("web_preview_url_input"));
        if let Some(wv) = &mut self.native_webview {
            if self.web_preview.req_reload {
                self.web_preview.req_reload = false;
                self.web_preview.picking = false;
                wv.reload();
            }
            if self.web_preview.req_back {
                self.web_preview.req_back = false;
                self.web_preview.picking = false;
                wv.go_back();
            }
            if self.web_preview.req_forward {
                self.web_preview.req_forward = false;
                self.web_preview.picking = false;
                wv.go_forward();
            }
            if self.web_preview.req_toggle_pick {
                self.web_preview.req_toggle_pick = false;
                self.web_preview.picking = !self.web_preview.picking;
                wv.set_picker_active(self.web_preview.picking);
            }
            for ev in wv.poll_events() {
                match ev {
                    WebPreviewEvent::Picked(el) => picked_elements.push(el),
                    WebPreviewEvent::PickerCancelled => picker_cancelled = true,
                    WebPreviewEvent::UrlChanged(u) => {
                        self.web_preview.current_url = u.clone();
                        if !url_focused {
                            self.web_preview.url_input = u;
                        }
                    }
                }
            }
            if let Some(cur) = wv.current_url() {
                if !cur.is_empty() && cur != self.web_preview.current_url {
                    self.web_preview.current_url = cur.clone();
                    if !url_focused {
                        self.web_preview.url_input = cur;
                    }
                }
            }
            let any_popup = egui::Popup::is_any_open(ctx);
            let visible_rect = if self.web_preview.active && !any_popup {
                self.web_preview.stage_rect
            } else {
                None
            };
            wv.sync_frame(visible_rect);
        } else {
            self.web_preview.req_reload = false;
            self.web_preview.req_back = false;
            self.web_preview.req_forward = false;
            self.web_preview.req_toggle_pick = false;
        }

        if picker_cancelled {
            self.web_preview.picking = false;
        }
        for el in picked_elements {
            self.web_preview.picking = false;
            self.web_preview.last_picked_summary =
                Some(format!("<{}> {}", el.tag, el.selector));
            self.send_picked_element_to_terminal(&el, ctx);
        }
    }

    fn poll_background(&mut self, ctx: &egui::Context) {
        self.terminals.poll_all();
        if self.terminals.sessions.iter().any(|s| s.has_pending_resize()) {
            ctx.request_repaint_after(Duration::from_millis(25));
        }
        self.poll_video_frame(ctx);
        self.poll_pdf_frame(ctx);
        self.poll_history_rx();
        if drain_git_rx(&mut self.git_rx, &mut self.git_badges) {
            self.last_git_refresh = Instant::now();
        }
        if self.last_mtime_check.elapsed() >= Duration::from_secs(2) {
            self.last_mtime_check = Instant::now();
            if self.git_rx.is_none() && self.last_git_refresh.elapsed() >= GIT_REFRESH_INTERVAL {
                self.trigger_git_refresh(ctx.clone());
            }
            let mut session_ids_changed = self.terminals.detect_new_session_ids();
            if self.terminals.refresh_agent_statuses() {
                session_ids_changed = true;
            }
            if session_ids_changed {
                self.persist_session();
            }
            if !self.editor_dirty {
                if let Some(path) = self.preview_path.clone() {
                    let is_text = matches!(
                        self.preview,
                        Some(PreviewContent::Text { .. } | PreviewContent::Markdown { .. })
                    );
                    if is_text {
                        let latest = file_mtime(&path);
                        if latest != self.preview_mtime {
                            self.open_preview(path, ctx);
                        }
                    }
                }
            }
            if self.web_preview.active {
                if let Some(p) = file_url_to_path(&self.web_preview.current_url) {
                    let latest = file_mtime(&p);
                    if latest != self.web_preview.file_mtime {
                        self.web_preview.file_mtime = latest;
                        if let Some(wv) = &self.native_webview {
                            wv.reload();
                        }
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_secs(2));
        }
        let now = Instant::now();
        let dock_status = self.terminals.dock_status(now);
        if dock_status != self.last_dock_status {
            self.last_dock_status = dock_status;
            self.dock_anim_step = 0;
            self.last_dock_anim_tick = now;
            apply_dock_status_frame(dock_status, 0);
        } else if dock_status == DockStatus::Waiting
            && self.settings.light_animations != GlowAnimationMode::Off
        {
            if self.last_dock_anim_tick.elapsed() >= Duration::from_millis(350) {
                self.dock_anim_step = (self.dock_anim_step + 1) % 4;
                self.last_dock_anim_tick = now;
                apply_dock_status_frame(DockStatus::Waiting, self.dock_anim_step);
            }
            ctx.request_repaint_after(Duration::from_millis(350));
        }
        let events = collect_attention_events(
            &mut self.last_project_run_states,
            self.terminals.project_run_states(now),
        );
        self.unseen_done_projects.retain(|id| {
            self.selected_id != Some(*id)
                && self.last_project_run_states.get(id) == Some(&ProjectRunState::Done)
        });
        for pid in &events.finished_done {
            if self.selected_id != Some(*pid) {
                self.unseen_done_projects.insert(*pid);
            }
        }
        if !events.finished_done.is_empty() || !events.started_waiting.is_empty() {
            request_dock_attention_critical();
        }
    }
}

impl eframe::App for RepoDeckApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.native_webview = None;
        if self.layout_dirty {
            let _ = self.store.save_settings(&self.settings);
            self.layout_dirty = false;
        }
        self.persist_session();
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        recover_swallowed_paste(&mut raw_input.events, &mut self.v_press_state);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::ui::macos_ime::install(&ctx);
        self.web_preview.stage_rect = None;
        self.poll_background(&ctx);

        let window_rect = ui.max_rect();
        let bg_painter = ctx.layer_painter(egui::LayerId::background());
        paint_ambient_backdrop(
            &bg_painter,
            window_rect,
            self.settings.glass_opacity,
            self.settings.glass_gloss,
        );

        // 3-Tier Opacity composited over the full-window backing panel:
        // Preview = 100% opaque, Chrome/Sidebar = medium (~93% eff.), Terminal = most translucent (~82% eff.).
        let chrome_opacity = (self.settings.glass_opacity - 0.14).clamp(0.35, 0.90);
        let activity_fill = glass_fill(0x1e, 0x20, 0x2b, chrome_opacity);
        let sidebar_fill = glass_fill(0x21, 0x23, 0x2f, chrome_opacity);
        let preview_fill = Color32::from_rgb(0x1b, 0x1c, 0x20);
        let terminal_layer_opacity = (self.settings.glass_opacity - 0.50).clamp(0.18, 0.52);
        let terminal_fill = glass_fill(0x14, 0x15, 0x1b, terminal_layer_opacity);
        let pill_fill = glass_fill(
            0x2d,
            0x31,
            0x3d,
            (self.settings.glass_opacity + 0.04).min(1.0),
        );
        let hairline = glass_border(self.settings.glass_gloss, false);
        let pill_border = glass_border(self.settings.glass_gloss, true);

        // Option 3 (open chrome title bar): top_strip blends directly into the rounded window
        // backing shell with zero border around the macOS traffic lights; 4 bento islands float below.
        egui::Panel::top("top_strip")
            .exact_size(40.0 + PANEL_HALF_GUTTER as f32)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: PANEL_GUTTER,
                        right: PANEL_GUTTER,
                        top: 2,
                        bottom: PANEL_HALF_GUTTER,
                    }),
            )
            .show(ui, |ui| {
                let top_rect = ui.max_rect();
                let strip_resp = ui.interact(
                    top_rect,
                    egui::Id::new("titlebar_drag"),
                    egui::Sense::click_and_drag(),
                );
                if strip_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                if strip_resp.double_clicked() {
                    let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                }
                let bar_w = ui.available_width();
                ui.allocate_ui_with_layout(
                    egui::vec2(bar_w, 38.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.add_space(4.0);
                        ui.spacing_mut().item_spacing.x = 6.0;
                        #[cfg(not(target_os = "macos"))]
                        {
                            if crate::ui::icons::icon_button(
                                ui,
                                Icon::Close,
                                10.0,
                                INK_SECONDARY,
                                "Close",
                            )
                            .clicked()
                            {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                            let (max_rect, max_resp) = ui
                                .allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                            if max_resp.hovered() {
                                ui.painter().rect_filled(
                                    max_rect,
                                    CornerRadius::same(5),
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                                );
                            }
                            ui.painter().rect_stroke(
                                max_rect.shrink(6.5),
                                CornerRadius::same(1),
                                Stroke::new(1.2, INK_SECONDARY),
                                egui::StrokeKind::Inside,
                            );
                            if max_resp.on_hover_text("Maximize").clicked() {
                                let is_max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_max));
                            }
                            let (min_rect, min_resp) = ui
                                .allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
                            if min_resp.hovered() {
                                ui.painter().rect_filled(
                                    min_rect,
                                    CornerRadius::same(5),
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                                );
                            }
                            let min_y = min_rect.center().y + 3.0;
                            ui.painter().line_segment(
                                [
                                    egui::pos2(min_rect.left() + 6.5, min_y),
                                    egui::pos2(min_rect.right() - 6.5, min_y),
                                ],
                                Stroke::new(1.3, INK_SECONDARY),
                            );
                            if min_resp.on_hover_text("Minimize").clicked() {
                                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                            }
                            ui.add_space(6.0);
                        }

                        let lang_tip = match self.settings.locale {
                            crate::state::Locale::En => "Switch language (EN -> TH)",
                            crate::state::Locale::Th => "สลับภาษา (TH -> EN)",
                        };
                        if top_icon_button(ui, Icon::Globe, pill_fill, pill_border, lang_tip)
                            .clicked()
                        {
                            self.settings.locale = self.settings.locale.toggled();
                            let _ = self.store.save_settings(&self.settings);
                        }

                        if top_icon_button(
                            ui,
                            Icon::LayoutReset,
                            pill_fill,
                            pill_border,
                            tr(self.settings.locale, TextKey::ResetLayout),
                        )
                        .clicked()
                        {
                            self.preview_docked_in_terminal = false;
                            self.docked_preview_active = false;
                            self.settings.terminal_expanded = false;
                            self.settings.sidebar_width = None;
                            self.settings.terminal_width = None;
                            self.settings.window_width = None;
                            self.settings.window_height = None;
                            self.layout_dirty = false;
                            self.last_layout_change = None;
                            let _ = self.store.save_settings(&self.settings);
                            self.pre_expand_term_w = None;
                            reset_window_layout(&ctx);
                        }

                        let glass_resp = top_icon_button(
                            ui,
                            Icon::Sliders,
                            pill_fill,
                            pill_border,
                            tr(self.settings.locale, TextKey::Glass),
                        );
                        egui::Popup::menu(&glass_resp)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                            .show(|ui| {
                                let pop_w = 256.0;
                                ui.set_width(pop_w);
                                ui.set_max_width(pop_w);
                                let mut changed = false;
                                egui::Frame::NONE
                                    .inner_margin(egui::Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        let inner_w = ui.available_width();
                                        ui.set_width(inner_w);
                                        ui.spacing_mut().item_spacing.y = 0.0;

                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            crate::ui::icons::draw_icon(
                                                ui,
                                                Icon::Sliders,
                                                12.0,
                                                ACCENT_CYAN,
                                            );
                                            ui.label(
                                                RichText::new(tr(
                                                    self.settings.locale,
                                                    TextKey::DisplaySettings,
                                                ))
                                                .font(font_semibold(12.0))
                                                .color(INK_PRIMARY),
                                            );
                                        });
                                        settings_hairline(ui, 6.0);

                                        changed |= settings_slider(
                                            ui,
                                            tr(self.settings.locale, TextKey::Opacity),
                                            &mut self.settings.glass_opacity,
                                            0.20..=1.0,
                                        );
                                        ui.add_space(8.0);
                                        changed |= settings_slider(
                                            ui,
                                            tr(self.settings.locale, TextKey::Gloss),
                                            &mut self.settings.glass_gloss,
                                            0.0..=1.0,
                                        );
                                        settings_hairline(ui, 8.0);

                                        changed |= settings_segmented_glow(
                                            ui,
                                            tr(self.settings.locale, TextKey::LightAnimations),
                                            &mut self.settings.light_animations,
                                            self.settings.locale,
                                        );
                                        settings_hairline(ui, 8.0);

                                        changed |= settings_toggle_switch(
                                            ui,
                                            tr(self.settings.locale, TextKey::WordWrap),
                                            &mut self.settings.preview_word_wrap,
                                        );
                                    });
                                if changed {
                                    apply_glass_visuals(
                                        &ctx,
                                        self.settings.glass_opacity,
                                        self.settings.glass_gloss,
                                    );
                                    let _ = self.store.save_settings(&self.settings);
                                }
                            });

                        let (cta_rect, cta_resp) =
                            ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
                        paint_gradient_cta(ui.painter(), cta_rect, 8, cta_resp.hovered());
                        crate::ui::icons::paint_icon(
                            ui.painter(),
                            cta_rect.shrink(6.5),
                            Icon::Terminal,
                            Color32::WHITE,
                        );
                        if cta_resp
                            .on_hover_text(tr(self.settings.locale, TextKey::NewTerminal))
                            .clicked()
                        {
                            self.spawn_ai_terminal(&ctx);
                        }

                        let agent_tip = format!("AI Agent: {}", self.settings.default_agent);
                        let agent_resp =
                            top_icon_button(ui, Icon::Bot, pill_fill, pill_border, &agent_tip);
                        egui::Popup::menu(&agent_resp).show(|ui| {
                            for profile in DEFAULT_AGENTS {
                                if ui
                                    .selectable_value(
                                        &mut self.settings.default_agent,
                                        profile.id.to_string(),
                                        profile.label,
                                    )
                                    .changed()
                                {
                                    let _ = self.store.save_settings(&self.settings);
                                }
                            }
                        });

                        if top_icon_button(
                            ui,
                            Icon::FolderPlus,
                            pill_fill,
                            pill_border,
                            tr(self.settings.locale, TextKey::ScanFolder),
                        )
                        .clicked()
                        {
                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                let found = scan_workspace(&folder, 2);
                                if found.is_empty() {
                                    let name = folder
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "project".into());
                                    let _ = self.store.upsert_project(&name, &folder);
                                } else {
                                    for proj in found {
                                        let _ = self.store.upsert_project(&proj.name, &proj.path);
                                    }
                                }
                                self.reload_projects(&ctx);
                            }
                        }

                        let left_w = ui.available_width().max(60.0);
                        ui.allocate_ui_with_layout(
                            egui::vec2(left_w, 38.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                #[cfg(target_os = "macos")]
                                ui.add_space(70.0);
                                #[cfg(not(target_os = "macos"))]
                                ui.add_space(6.0);
                                if let Some(note) = &self.status_note {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(note).small().color(STATUS_ROSE),
                                        )
                                        .truncate(),
                                    );
                                }
                            },
                        );
                    },
                );
                // Center brand logo + title + version on the true window center (macOS style),
                // clamped gently if the window becomes very narrow.
                let title_font = font_semibold(14.5);
                let ver_font = egui::FontId::monospace(11.0);
                let title_w = ui
                    .painter()
                    .layout_no_wrap("RepoDeck".to_string(), title_font.clone(), INK_PRIMARY)
                    .size()
                    .x;
                let ver_label = concat!("v", env!("CARGO_PKG_VERSION"));
                let ver_w = ui
                    .painter()
                    .layout_no_wrap(ver_label.to_string(), ver_font.clone(), INK_MUTED)
                    .size()
                    .x;
                let logo_sz = 20.0;
                let gap = 6.0;
                let total_w = logo_sz + gap + title_w + gap + ver_w;
                let min_x = if cfg!(target_os = "macos") {
                    top_rect.left() + 74.0
                } else {
                    top_rect.left() + 12.0
                };
                // Reserve space for the 6 right-side icon buttons (~210px on macOS).
                let max_x = (top_rect.right() - 220.0 - total_w).max(min_x);
                let start_x = (top_rect.center().x - total_w * 0.5).clamp(min_x, max_x);
                let center_rect = egui::Rect::from_min_size(
                    egui::pos2(start_x, top_rect.top()),
                    egui::vec2(total_w, 38.0),
                );
                let mut center_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(center_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                center_ui.spacing_mut().item_spacing.x = gap;
                draw_brand_logo(&mut center_ui, logo_sz);
                center_ui.label(
                    RichText::new("RepoDeck")
                        .font(title_font)
                        .color(INK_PRIMARY),
                );
                center_ui.label(RichText::new(ver_label).font(ver_font).color(INK_MUTED));
            });

        egui::Panel::left("activity_bar")
            .exact_size(40.0 + PANEL_GUTTER as f32 + PANEL_HALF_GUTTER as f32)
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: PANEL_GUTTER,
                        right: PANEL_HALF_GUTTER,
                        top: PANEL_HALF_GUTTER,
                        bottom: PANEL_GUTTER,
                    }),
            )
            .show(ui, |ui| {
                let act_card = egui::Frame::NONE
                    .fill(activity_fill)
                    .stroke(Stroke::new(1.0, hairline))
                    .corner_radius(CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::symmetric(8, 10))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.vertical_centered(|ui| {
                            for (tab, icon, tip) in [
                                (
                                    SideTab::Projects,
                                    Icon::Layers,
                                    tr(self.settings.locale, TextKey::Projects),
                                ),
                                (
                                    SideTab::Files,
                                    Icon::FolderOpen,
                                    tr(self.settings.locale, TextKey::Files),
                                ),
                                (
                                    SideTab::History,
                                    Icon::History,
                                    tr(self.settings.locale, TextKey::ChatHistory),
                                ),
                            ] {
                                let active = self.active_side_tab == tab;
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(24.0, 24.0),
                                    egui::Sense::click(),
                                );
                                if active {
                                    ui.painter().rect(
                                        rect,
                                        CornerRadius::same(7),
                                        Color32::from_rgba_unmultiplied(18, 92, 114, 155),
                                        Stroke::new(
                                            1.0,
                                            Color32::from_rgba_unmultiplied(46, 216, 243, 130),
                                        ),
                                        egui::StrokeKind::Inside,
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        CornerRadius::same(7),
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                                    );
                                }
                                let col = if active { ACCENT_CYAN } else { INK_MUTED };
                                crate::ui::icons::paint_icon(
                                    ui.painter(),
                                    rect.shrink(5.5),
                                    icon,
                                    col,
                                );
                                if resp.on_hover_text(tip).clicked() {
                                    self.active_side_tab = tab;
                                    if tab == SideTab::History {
                                        self.trigger_history_refresh(ctx.clone());
                                    }
                                }
                                ui.add_space(4.0);
                            }
                        });
                    });
                paint_gloss_overlay(
                    ui.painter(),
                    act_card.response.rect,
                    self.settings.glass_gloss * 0.45,
                );
            });

        egui::Panel::left("sidebar_zone")
            .default_size(self.settings.sidebar_width.unwrap_or(SIDEBAR_DEFAULT_W))
            .min_size(SIDEBAR_MIN_W)
            .resizable(true)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin {
                        left: PANEL_HALF_GUTTER,
                        right: PANEL_HALF_GUTTER,
                        top: PANEL_HALF_GUTTER,
                        bottom: PANEL_GUTTER,
                    }),
            )
            .show(ui, |ui| {
                let side_card = egui::Frame::NONE
                    .fill(sidebar_fill)
                    .stroke(Stroke::new(1.0, hairline))
                    .corner_radius(CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.set_max_width(ui.available_width());
                        match self.active_side_tab {
                            SideTab::Projects => {
                                let action = show_sidebar(
                                    ui,
                                    self.settings.locale,
                                    &mut self.search,
                                    &self.projects,
                                    self.selected_id,
                                    &self.git_badges,
                                    &self.project_metas,
                                    &self.terminals,
                                    self.settings.light_animations,
                                    &self.unseen_done_projects,
                                );
                                if let Some(act) = action {
                                    match act {
                                        SidebarAction::Select(id) => {
                                            self.unseen_done_projects.remove(&id);
                                            let changed = self.selected_id != Some(id);
                                            self.selected_id = Some(id);
                                            if changed {
                                                let _ = self.store.record_project_open(id);
                                                if let Ok(list) = self.store.list_projects() {
                                                    self.projects = list;
                                                }
                                                self.history_entries.clear();
                                                self.history_project_id = None;
                                                self.history_agent_filter = None;
                                                if self.active_side_tab == SideTab::History {
                                                    self.trigger_history_refresh(ctx.clone());
                                                }
                                            }
                                            let root = self
                                                .selected_project()
                                                .filter(|p| p.path.exists())
                                                .map(|p| p.path.clone());
                                            self.explorer.set_root(root);
                                            if changed && !self.editor_dirty {
                                                self.restore_selected_project_preview(&ctx);
                                            }
                                            let existing_sid = self
                                                .terminals
                                                .sessions
                                                .iter()
                                                .rev()
                                                .find(|s| s.project_id == id && s.alive)
                                                .or_else(|| {
                                                    self.terminals
                                                        .sessions
                                                        .iter()
                                                        .rev()
                                                        .find(|s| s.project_id == id)
                                                })
                                                .map(|s| s.id);
                                            if let Some(sid) = existing_sid {
                                                self.focused_terminal = Some(sid);
                                                self.persist_session();
                                            } else if !self
                                                .restore_pending_terminals_for_project(&ctx, id)
                                            {
                                                self.spawn_ai_terminal_with_resume(&ctx, true);
                                            }
                                        }
                                        SidebarAction::TogglePin(id, pinned) => {
                                            let _ = self.store.set_pinned(id, pinned);
                                            self.reload_projects(&ctx);
                                        }
                                        SidebarAction::Relocate(id) => {
                                            if let Some(new_dir) =
                                                rfd::FileDialog::new().pick_folder()
                                            {
                                                match self.store.relocate_project(id, &new_dir) {
                                                    Ok(_) => {
                                                        if self.selected_id == Some(id) {
                                                            self.explorer.set_root(Some(new_dir));
                                                        }
                                                        self.status_note = None;
                                                    }
                                                    Err(err) => {
                                                        self.status_note = Some(err.to_string())
                                                    }
                                                }
                                                self.reload_projects(&ctx);
                                            }
                                        }
                                        SidebarAction::Remove(id) => {
                                            self.unseen_done_projects.remove(&id);
                                            if let Err(err) = self.store.remove_project(id) {
                                                self.status_note = Some(err.to_string());
                                            }
                                            self.pending_terminals.retain(|t| t.project_id != id);
                                            self.reload_projects(&ctx);
                                            self.persist_session();
                                        }
                                    }
                                }
                            }
                            SideTab::Files => {
                                let title = self
                                    .selected_project()
                                    .map(|p| p.name.clone())
                                    .unwrap_or_else(|| "-".into());
                                let modified = self
                                    .selected_id
                                    .and_then(|id| self.git_badges.get(&id))
                                    .map(|b| &b.modified_paths);
                                if let Some(action) = self.explorer.show(
                                    ui,
                                    &title,
                                    tr(self.settings.locale, TextKey::SearchFiles),
                                    tr(self.settings.locale, TextKey::NewFile),
                                    tr(self.settings.locale, TextKey::NewFolder),
                                    tr(self.settings.locale, TextKey::Paste),
                                    tr(self.settings.locale, TextKey::RevealInFileManager),
                                    tr(self.settings.locale, TextKey::Rename),
                                    tr(self.settings.locale, TextKey::Delete),
                                    tr(self.settings.locale, TextKey::Cancel),
                                    modified,
                                ) {
                                    match action {
                                        ExplorerAction::OpenFile(file) => {
                                            if self.preview_docked_in_terminal {
                                                self.docked_preview_active = true;
                                            }
                                            self.open_preview(file, &ctx);
                                        }
                                        ExplorerAction::Renamed { old, new } => {
                                            if let Some(cur) = self.preview_path.clone() {
                                                let mapped = remap_path(&cur, &old, &new);
                                                if mapped != cur {
                                                    if !self.editor_dirty && mapped.is_file() {
                                                        self.open_preview(mapped, &ctx);
                                                    } else {
                                                        self.preview_path = Some(mapped.clone());
                                                        self.set_selected_project_preview(Some(
                                                            &mapped,
                                                        ));
                                                        self.persist_session();
                                                    }
                                                }
                                            }
                                        }
                                        ExplorerAction::Deleted(deleted) => {
                                            let prev_len = self.pinned_previews.len();
                                            self.pinned_previews.retain(|p| {
                                                p != &deleted && !p.starts_with(&deleted)
                                            });
                                            if self.pinned_previews.len() != prev_len {
                                                if let Some(id) = self.selected_id {
                                                    let _ = self
                                                        .store
                                                        .save_pinned_preview_paths(
                                                            id,
                                                            &self.pinned_previews,
                                                        );
                                                }
                                            }
                                            if self.preview_path.as_ref().is_some_and(|cur| {
                                                cur == &deleted || cur.starts_with(&deleted)
                                            }) {
                                                self.editor_dirty = false;
                                                self.close_preview(&ctx);
                                            }
                                        }
                                        ExplorerAction::Pasted(paths) => {
                                            self.trigger_git_refresh(ctx.clone());
                                            self.status_note = None;
                                            if paths.len() == 1 && paths[0].is_file() {
                                                if self.preview_docked_in_terminal {
                                                    self.docked_preview_active = true;
                                                }
                                                self.open_preview(paths[0].clone(), &ctx);
                                            }
                                        }
                                        ExplorerAction::Refresh => {
                                            self.trigger_git_refresh(ctx.clone());
                                        }
                                        ExplorerAction::Error(msg) => {
                                            self.status_note = Some(msg);
                                        }
                                    }
                                }
                            }
                            SideTab::History => {
                                if self.selected_id != self.history_project_id
                                    && !self.history_loading
                                {
                                    self.trigger_history_refresh(ctx.clone());
                                }
                                let proj_name = self.selected_project().map(|p| p.name.clone());
                                let open_sessions: HashSet<(String, String)> = self
                                    .terminals
                                    .sessions
                                    .iter()
                                    .filter(|s| {
                                        s.alive && Some(s.project_id) == self.selected_id
                                    })
                                    .filter_map(|s| {
                                        s.external_session_id
                                            .as_ref()
                                            .map(|sid| (s.agent_id.clone(), sid.clone()))
                                    })
                                    .collect();
                                let focused_session = self
                                    .focused_terminal
                                    .and_then(|fid| self.terminals.get(fid))
                                    .filter(|s| {
                                        s.alive && Some(s.project_id) == self.selected_id
                                    })
                                    .and_then(|s| {
                                        s.external_session_id
                                            .as_deref()
                                            .map(|sid| (s.agent_id.as_str(), sid))
                                    });
                                let action = show_history_pane(
                                    ui,
                                    self.settings.locale,
                                    proj_name.as_deref(),
                                    &mut self.history_search,
                                    &mut self.history_agent_filter,
                                    &self.history_entries,
                                    self.history_loading,
                                    &open_sessions,
                                    focused_session,
                                );
                                if let Some(act) = action {
                                    match act {
                                        HistoryAction::Refresh => {
                                            self.trigger_history_refresh(ctx.clone());
                                        }
                                        HistoryAction::Open(entry) => {
                                            self.open_history_session(entry, &ctx);
                                        }
                                    }
                                }
                            }
                        }
                    });
                paint_gloss_overlay(
                    ui.painter(),
                    side_card.response.rect,
                    self.settings.glass_gloss * 0.45,
                );
            });

        let mut out = WorkbenchOutcome::default();

        let selected_id = self.selected_id;
        let visible_ids: Vec<u64> = self
            .terminals
            .sessions
            .iter()
            .filter(|s| Some(s.project_id) == selected_id)
            .map(|s| s.id)
            .collect();
        let visible_active = active_terminal_for_project(
            self.terminals.sessions.iter().map(|s| (s.id, s.project_id)),
            selected_id,
            self.focused_terminal,
        );

        let main_w = ui.available_width();
        let can_split = main_w >= TERMINAL_MIN_W + PREVIEW_EXPAND_W;
        let saved_term_w = egui::containers::panel::PanelState::load(
            &ctx,
            egui::Id::new("terminal_panel"),
        )
        .map(|s| s.outer_rect.width())
        .unwrap_or_else(|| self.settings.terminal_width.unwrap_or(TERMINAL_DEFAULT_W))
        .max(TERMINAL_MIN_W);
        if visible_active.is_some() {
            if self.settings.terminal_expanded {
                self.preview_docked_in_terminal = true;
            } else {
                self.preview_docked_in_terminal = update_preview_dock_state(
                    self.preview_docked_in_terminal,
                    main_w,
                    saved_term_w,
                    PREVIEW_COLLAPSE_W,
                    PREVIEW_EXPAND_W,
                );
                if !self.preview_docked_in_terminal {
                    self.docked_preview_active = false;
                }
            }
        } else {
            self.preview_docked_in_terminal = false;
            self.docked_preview_active = false;
        }

        // Terminal tab shortcuts (Cmd on macOS, Ctrl on Win/Linux) when no text field is focused.
        if selected_id.is_some() && self.renaming_tab.is_none() && !ctx.egui_wants_keyboard_input()
        {
            ctx.input(|i| {
                let cmd = i.modifiers.command;
                if !cmd {
                    return;
                }
                if i.key_pressed(egui::Key::T) && !i.modifiers.shift {
                    self.docked_preview_active = false;
                    out.spawn_another = true;
                } else if i.key_pressed(egui::Key::W) && !i.modifiers.shift {
                    if !(self.preview_docked_in_terminal && self.docked_preview_active) {
                        if let Some(sid) = visible_active {
                            out.closed_from_panel.push(sid);
                        }
                    }
                } else if i.modifiers.shift && i.key_pressed(egui::Key::OpenBracket) {
                    if let Some(cur) = visible_active {
                        if let Some(next) = cycle_tab_id(&visible_ids, cur, -1) {
                            self.docked_preview_active = false;
                            self.focused_terminal = Some(next);
                        }
                    }
                } else if i.modifiers.shift && i.key_pressed(egui::Key::CloseBracket) {
                    if let Some(cur) = visible_active {
                        if let Some(next) = cycle_tab_id(&visible_ids, cur, 1) {
                            self.docked_preview_active = false;
                            self.focused_terminal = Some(next);
                        }
                    }
                } else {
                    const NUM_KEYS: [egui::Key; 9] = [
                        egui::Key::Num1,
                        egui::Key::Num2,
                        egui::Key::Num3,
                        egui::Key::Num4,
                        egui::Key::Num5,
                        egui::Key::Num6,
                        egui::Key::Num7,
                        egui::Key::Num8,
                        egui::Key::Num9,
                    ];
                    for (idx, k) in NUM_KEYS.iter().enumerate() {
                        if i.key_pressed(*k) {
                            if let Some(&sid) = visible_ids.get(idx) {
                                self.docked_preview_active = false;
                                self.focused_terminal = Some(sid);
                            }
                            break;
                        }
                    }
                }
            });
        }

        if let Some(active_sid) = visible_active {
            self.focused_terminal = Some(active_sid);
            if !(self.preview_docked_in_terminal && self.docked_preview_active) {
                if let Some(sess) = self.terminals.get_mut(active_sid) {
                    sess.has_unread_output = false;
                }
            }
        }

        if let (Some(active_sid), true) = (visible_active, self.preview_docked_in_terminal) {
            let mut undock_to_term_w: Option<(f32, f32)> = None;
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(egui::Margin {
                            left: PANEL_HALF_GUTTER,
                            right: PANEL_GUTTER,
                            top: PANEL_HALF_GUTTER,
                            bottom: PANEL_GUTTER,
                        }),
                )
                .show(ui, |ui| {
                    let card_rect = self.show_terminal_card(
                        ui,
                        &ctx,
                        active_sid,
                        selected_id,
                        true,
                        can_split,
                        terminal_fill,
                        preview_fill,
                        hairline,
                        &mut out,
                    );
                    if can_split {
                        let edge_rect = egui::Rect::from_min_max(
                            card_rect.left_top(),
                            egui::pos2(card_rect.left() + 8.0, card_rect.bottom()),
                        );
                        let edge_resp = ui.interact(
                            edge_rect,
                            egui::Id::new("docked_preview_undock_edge"),
                            egui::Sense::drag(),
                        );
                        if edge_resp.hovered() || edge_resp.dragged() {
                            ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                            ui.painter().line_segment(
                                [
                                    egui::pos2(card_rect.left() + 1.0, card_rect.top() + 10.0),
                                    egui::pos2(card_rect.left() + 1.0, card_rect.bottom() - 10.0),
                                ],
                                Stroke::new(2.0, ACCENT_CYAN),
                            );
                        }
                        if edge_resp.dragged() {
                            if let Some(ptr) = ctx.input(|i| i.pointer.interact_pos()) {
                                let drag_x = ptr.x - card_rect.left();
                                if drag_x >= 36.0 {
                                    let target_preview_w = drag_x
                                        .max(PREVIEW_EXPAND_W)
                                        .min(main_w - TERMINAL_MIN_W);
                                    let new_term_w = (main_w - target_preview_w).max(TERMINAL_MIN_W);
                                    undock_to_term_w = Some((new_term_w, card_rect.height()));
                                }
                            }
                        }
                    }
                });
            if let Some((new_term_w, h)) = undock_to_term_w {
                ctx.data_mut(|d| {
                    d.insert_persisted(
                        egui::Id::new("terminal_panel"),
                        egui::containers::panel::PanelState {
                            outer_rect: egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(new_term_w, h),
                            ),
                        },
                    );
                });
                if self.settings.terminal_expanded {
                    self.settings.terminal_expanded = false;
                    let _ = self.store.save_settings(&self.settings);
                }
                self.settings.terminal_width = Some(new_term_w.clamp(TERMINAL_MIN_W, 3000.0));
                self.layout_dirty = true;
                self.last_layout_change = Some(Instant::now());
                self.pre_expand_term_w = None;
                self.preview_docked_in_terminal = false;
                self.docked_preview_active = false;
                ctx.request_repaint();
            }
        } else {
            if let Some(active_sid) = visible_active {
                egui::Panel::right("terminal_panel")
                    .default_size(self.settings.terminal_width.unwrap_or(TERMINAL_DEFAULT_W))
                    .min_size(TERMINAL_MIN_W)
                    .resizable(true)
                    .show_separator_line(false)
                    .frame(
                        egui::Frame::NONE
                            .fill(Color32::TRANSPARENT)
                            .inner_margin(egui::Margin {
                                left: PANEL_HALF_GUTTER,
                                right: PANEL_GUTTER,
                                top: PANEL_HALF_GUTTER,
                                bottom: PANEL_GUTTER,
                            }),
                    )
                    .show(ui, |ui| {
                        self.show_terminal_card(
                            ui,
                            &ctx,
                            active_sid,
                            selected_id,
                            false,
                            can_split,
                            terminal_fill,
                            preview_fill,
                            hairline,
                            &mut out,
                        );
                    });
            }

            let preview_right_margin = if visible_active.is_some() {
                PANEL_HALF_GUTTER
            } else {
                PANEL_GUTTER
            };
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(Color32::TRANSPARENT)
                        .inner_margin(egui::Margin {
                            left: PANEL_HALF_GUTTER,
                            right: preview_right_margin,
                            top: PANEL_HALF_GUTTER,
                            bottom: PANEL_GUTTER,
                        }),
                )
                .show(ui, |ui| {
                    let prev_card = egui::Frame::NONE
                        .fill(preview_fill)
                        .stroke(Stroke::new(1.0, hairline))
                        .corner_radius(CornerRadius::same(RADIUS_PANEL))
                        .inner_margin(egui::Margin::same(0))
                        .show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            let mut behavior = WorkbenchBehavior {
                                locale: self.settings.locale,
                                preview_path: self.preview_path.as_ref(),
                                preview: self.preview.as_ref(),
                                preview_word_wrap: self.settings.preview_word_wrap,
                                editing_preview: &mut self.editing_preview,
                                editor_buffer: &mut self.editor_buffer,
                                editor_dirty: &mut self.editor_dirty,
                                md_cache: &mut self.md_cache,
                                preview_texture: self.preview_texture.as_ref(),
                                preview_media_error: self.preview_media_error.as_deref(),
                                media_player: &mut self.media_player,
                                media_volume: &mut self.settings.media_volume,
                                volume_changed: false,
                                request_video_frame: false,
                                model_viewer: &mut self.model_viewer,
                                pdf_viewer: &mut self.pdf_viewer,
                                web_preview: &mut self.web_preview,
                                terminals: &mut self.terminals,
                                focused_terminal: &mut self.focused_terminal,
                                request_preview_reload: false,
                                request_preview_save: false,
                                request_preview_close: false,
                                pinned_previews: &self.pinned_previews,
                                open_preview_tab: None,
                                toggle_pin_preview: None,
                                close_preview_tab: None,
                                open_preview_path: None,
                                close_sessions: Vec::new(),
                            };
                            behavior.show_preview(ui);
                            out.reload = behavior.request_preview_reload;
                            out.save = behavior.request_preview_save;
                            out.close_preview = behavior.request_preview_close;
                            out.open_preview_tab = behavior.open_preview_tab;
                            out.toggle_pin_preview = behavior.toggle_pin_preview;
                            out.close_preview_tab = behavior.close_preview_tab;
                            out.volume_changed |= behavior.volume_changed;
                            out.request_video_frame |= behavior.request_video_frame;
                            out.request_pdf_page = self.pdf_viewer.requested_page.take();
                        });
                    paint_gloss_overlay(
                        ui.painter(),
                        prev_card.response.rect,
                        self.settings.glass_gloss * 0.35,
                    );
                });
        }

        // Crisp outer glass bezel around the whole backing shell so all edges feel unified.
        let fg_painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("window_outer_bezel"),
        ));
        fg_painter.rect_stroke(
            window_rect,
            CornerRadius::same(RADIUS_WINDOW),
            Stroke::new(1.0, pill_border),
            egui::StrokeKind::Inside,
        );

        if out.toggle_terminal_expand {
            if !self.preview_docked_in_terminal {
                self.pre_expand_term_w = Some(saved_term_w);
                self.settings.terminal_expanded = true;
                let _ = self.store.save_settings(&self.settings);
                self.preview_docked_in_terminal = true;
                self.docked_preview_active = false;
                ctx.request_repaint();
            } else if can_split {
                let restored_w = self
                    .pre_expand_term_w
                    .take()
                    .unwrap_or(TERMINAL_DEFAULT_W)
                    .clamp(
                        TERMINAL_MIN_W,
                        (main_w - PREVIEW_EXPAND_W).max(TERMINAL_MIN_W),
                    );
                ctx.data_mut(|d| {
                    d.insert_persisted(
                        egui::Id::new("terminal_panel"),
                        egui::containers::panel::PanelState {
                            outer_rect: egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(restored_w, window_rect.height()),
                            ),
                        },
                    );
                });
                self.settings.terminal_expanded = false;
                let _ = self.store.save_settings(&self.settings);
                self.preview_docked_in_terminal = false;
                self.docked_preview_active = false;
                ctx.request_repaint();
            }
        }
        if out.volume_changed {
            let _ = self.store.save_settings(&self.settings);
        }
        if out.request_video_frame {
            if let Some(path) = self.preview_path.clone() {
                let pos = self.media_player.current_position();
                self.refresh_video_texture(&path, pos, &ctx);
            }
        }
        if let Some(page) = out.request_pdf_page {
            if let Some(path) = self.preview_path.clone() {
                self.refresh_pdf_texture(&path, page, &ctx);
            }
        }
        for sid in out.closed_from_panel {
            self.close_terminal(sid);
        }
        if let Some(agent) = out.spawn_agent_override {
            self.docked_preview_active = false;
            self.spawn_ai_terminal_with_agent(&ctx, Some(&agent), false);
        } else if out.spawn_another {
            self.docked_preview_active = false;
            self.spawn_ai_terminal(&ctx);
        }
        if out.save {
            self.save_preview();
        }
        if let Some(path) = out.toggle_pin_preview {
            self.toggle_pin_preview(path);
        }
        if let Some(path) = out.close_preview_tab {
            self.close_preview_tab(path, &ctx);
        } else if out.close_preview {
            self.close_preview(&ctx);
        }
        if let Some(path) = out.open_preview_tab {
            self.open_preview(path, &ctx);
        }
        if let Some(path) = out.open_from_terminal {
            if self.preview_docked_in_terminal {
                self.docked_preview_active = true;
            }
            self.open_preview(path, &ctx);
        }
        if out.reload {
            if let Some(p) = self.preview_path.clone() {
                self.open_preview(p, &ctx);
            }
        }
        self.sync_web_preview(&ctx);
        let live_sidebar_w = egui::containers::panel::PanelState::load(
            &ctx,
            egui::Id::new("sidebar_zone"),
        )
        .map(|s| s.outer_rect.width());
        let live_terminal_w = if !self.preview_docked_in_terminal && visible_active.is_some() {
            egui::containers::panel::PanelState::load(&ctx, egui::Id::new("terminal_panel"))
                .map(|s| s.outer_rect.width())
        } else {
            None
        };
        let is_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let live_window_size = (!is_fullscreen).then_some((window_rect.width(), window_rect.height()));
        if sync_resized_layout(
            &mut self.settings,
            live_sidebar_w,
            live_terminal_w,
            live_window_size,
        ) {
            self.layout_dirty = true;
            self.last_layout_change = Some(Instant::now());
        }
        if self.layout_dirty {
            if !ctx.input(|i| i.pointer.any_down())
                && self
                    .last_layout_change
                    .is_some_and(|t| t.elapsed() >= Duration::from_millis(350))
            {
                let _ = self.store.save_settings(&self.settings);
                self.layout_dirty = false;
                self.last_layout_change = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(400));
            }
        }
        let ime_active = ctx.output(|o| o.ime.is_some());
        crate::ui::macos_ime::set_ime_active(ime_active);
        crate::ui::macos_ime::clear_pending_text();
    }
}

type VideoFrameResult = (PathBuf, Result<egui::ColorImage, String>);
type PdfFrameResult = (PathBuf, usize, Result<PdfPageRender, String>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArmedAction {
    DiscardOnClose,
    OverwriteOnSave,
}

#[derive(Default)]
struct PasteKeyState {
    press_seen: bool,
    paste_seen: bool,
}

/// egui-winit eats the Cmd+V (Ctrl+V on Win/Linux) key press and only emits `Event::Paste`
/// when the clipboard holds plain text, so image pastes vanish. Its V *release* still arrives,
/// so a release with no matching press or Paste means a swallowed paste: re-inject the press.
fn recover_swallowed_paste(events: &mut Vec<egui::Event>, st: &mut PasteKeyState) {
    let mut inject_at = Vec::new();
    for (idx, ev) in events.iter().enumerate() {
        match ev {
            egui::Event::Paste(_) => st.paste_seen = true,
            egui::Event::Key {
                key: egui::Key::V,
                pressed: true,
                ..
            } => st.press_seen = true,
            egui::Event::Key {
                key: egui::Key::V,
                pressed: false,
                ..
            } => {
                if !st.press_seen && !st.paste_seen {
                    inject_at.push(idx);
                }
                *st = PasteKeyState::default();
            }
            _ => {}
        }
    }
    for idx in inject_at.into_iter().rev() {
        events.insert(
            idx,
            egui::Event::Key {
                key: egui::Key::V,
                physical_key: Some(egui::Key::V),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
        );
    }
}

/// Restore default window size (centered) and default panel widths.
const SIDEBAR_MIN_W: f32 = 120.0;
const SIDEBAR_DEFAULT_W: f32 = 240.0;
const WINDOW_DEFAULT_W: f32 = 1280.0;
const WINDOW_DEFAULT_H: f32 = 800.0;
const PREVIEW_COLLAPSE_W: f32 = 280.0;
const PREVIEW_EXPAND_W: f32 = 310.0;
const TERMINAL_MIN_W: f32 = 240.0;
const TERMINAL_DEFAULT_W: f32 = 396.0;

fn sync_resized_layout(
    settings: &mut AppSettings,
    sidebar_w: Option<f32>,
    terminal_w: Option<f32>,
    window_size: Option<(f32, f32)>,
) -> bool {
    let mut changed = false;
    if let Some(w) = sidebar_w {
        let cur = settings.sidebar_width.unwrap_or(SIDEBAR_DEFAULT_W);
        if w.is_finite() && w >= SIDEBAR_MIN_W && (w - cur).abs() >= 0.5 {
            settings.sidebar_width = Some(w.clamp(SIDEBAR_MIN_W, 900.0));
            changed = true;
        }
    }
    if let Some(w) = terminal_w {
        let cur = settings.terminal_width.unwrap_or(TERMINAL_DEFAULT_W);
        if w.is_finite() && w >= TERMINAL_MIN_W && (w - cur).abs() >= 0.5 {
            settings.terminal_width = Some(w.clamp(TERMINAL_MIN_W, 3000.0));
            changed = true;
        }
    }
    if let Some((w, h)) = window_size {
        let cur_w = settings.window_width.unwrap_or(WINDOW_DEFAULT_W);
        let cur_h = settings.window_height.unwrap_or(WINDOW_DEFAULT_H);
        if w.is_finite()
            && h.is_finite()
            && w >= 900.0
            && h >= 600.0
            && ((w - cur_w).abs() >= 0.5 || (h - cur_h).abs() >= 0.5)
        {
            settings.window_width = Some(w.clamp(900.0, 6000.0));
            settings.window_height = Some(h.clamp(600.0, 4000.0));
            changed = true;
        }
    }
    changed
}

#[derive(Default)]
struct WorkbenchOutcome {
    spawn_another: bool,
    spawn_agent_override: Option<String>,
    closed_from_panel: Vec<u64>,
    open_from_terminal: Option<PathBuf>,
    reload: bool,
    save: bool,
    close_preview: bool,
    open_preview_tab: Option<PathBuf>,
    toggle_pin_preview: Option<PathBuf>,
    close_preview_tab: Option<PathBuf>,
    volume_changed: bool,
    request_video_frame: bool,
    request_pdf_page: Option<usize>,
    toggle_terminal_expand: bool,
}

fn update_preview_dock_state(
    docked: bool,
    main_w: f32,
    term_w: f32,
    collapse_threshold: f32,
    expand_threshold: f32,
) -> bool {
    let preview_w = main_w - term_w;
    if docked {
        preview_w < expand_threshold
    } else {
        preview_w < collapse_threshold
    }
}

impl RepoDeckApp {
    #[allow(clippy::too_many_arguments)]
    fn show_terminal_card(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        active_sid: u64,
        selected_id: Option<i64>,
        docked_preview: bool,
        can_split: bool,
        terminal_fill: Color32,
        preview_fill: Color32,
        hairline: Color32,
        out: &mut WorkbenchOutcome,
    ) -> egui::Rect {
        let showing_docked_preview = docked_preview && self.docked_preview_active;
        let card_fill = if showing_docked_preview {
            preview_fill
        } else {
            terminal_fill
        };
        let panel_w = ui.available_width();
        ui.set_max_width(panel_w);
        let term_card = egui::Frame::NONE
            .fill(card_fill)
            .stroke(Stroke::new(1.0, hairline))
            .corner_radius(CornerRadius::same(RADIUS_PANEL))
            .inner_margin(egui::Margin::same(0))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                let bar_w = ui.available_width();
                let bar_resp = ui.allocate_ui_with_layout(
                    egui::vec2(bar_w, 40.0),
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        ui.add_space(8.0);
                        ui.spacing_mut().item_spacing.x = 4.0;

                        let more_resp = tab_bar_icon_button(
                            ui,
                            Icon::MoreVertical,
                            tr(self.settings.locale, TextKey::MoreActions),
                        );
                        egui::Popup::menu(&more_resp).show(|ui| {
                            if let Some(sess) = self.terminals.get(active_sid) {
                                let proj_path = sess.project_path.clone();
                                let screen_txt = sess.parser.screen().contents();
                                let cur_title = sess.custom_title.clone();
                                if ui
                                    .button(tr(self.settings.locale, TextKey::CopyScreen))
                                    .clicked()
                                {
                                    ui.ctx().copy_text(screen_txt);
                                    ui.close();
                                }
                                if ui
                                    .button(tr(self.settings.locale, TextKey::OpenExternal))
                                    .clicked()
                                {
                                    let _ = crate::terminal::open_external_terminal(&proj_path);
                                    ui.close();
                                }
                                if ui
                                    .button(tr(self.settings.locale, TextKey::RenameTab))
                                    .clicked()
                                {
                                    self.renaming_tab =
                                        Some((active_sid, cur_title.unwrap_or_default()));
                                    self.rename_needs_focus = true;
                                    ui.close();
                                }
                                ui.separator();
                                if ui
                                    .button(tr(self.settings.locale, TextKey::CloseTab))
                                    .clicked()
                                {
                                    out.closed_from_panel.push(active_sid);
                                    ui.close();
                                }
                            }
                        });

                        let plus_tip = format!(
                            "{} (Right-click: choose agent)",
                            tr(self.settings.locale, TextKey::NewTerminal)
                        );
                        let plus_resp = tab_bar_icon_button(ui, Icon::Plus, &plus_tip);
                        if plus_resp.clicked() {
                            self.docked_preview_active = false;
                            out.spawn_another = true;
                        }
                        egui::Popup::context_menu(&plus_resp).show(|ui| {
                            for profile in DEFAULT_AGENTS {
                                if ui.button(profile.label).clicked() {
                                    self.docked_preview_active = false;
                                    out.spawn_agent_override = Some(profile.id.to_string());
                                    ui.close();
                                }
                            }
                        });

                        if !showing_docked_preview
                            && tab_bar_icon_button(
                                ui,
                                Icon::Refresh,
                                tr(self.settings.locale, TextKey::RefreshTerminal),
                            )
                            .clicked()
                        {
                            if let Some(sess) = self.terminals.get_mut(active_sid) {
                                sess.force_redraw();
                                ctx.request_repaint_after(Duration::from_millis(65));
                            }
                        }

                        if !docked_preview {
                            if tab_bar_icon_button(
                                ui,
                                Icon::ChevronLeft,
                                tr(self.settings.locale, TextKey::ExpandTerminalLeft),
                            )
                            .clicked()
                            {
                                out.toggle_terminal_expand = true;
                            }
                        } else if can_split
                            && tab_bar_icon_button(
                                ui,
                                Icon::ChevronRight,
                                tr(self.settings.locale, TextKey::CollapseTerminalRight),
                            )
                            .clicked()
                        {
                            out.toggle_terminal_expand = true;
                        }

                        let (sep_r, _) =
                            ui.allocate_exact_size(egui::vec2(5.0, 18.0), egui::Sense::hover());
                        ui.painter().line_segment(
                            [
                                egui::pos2(sep_r.center().x, sep_r.top()),
                                egui::pos2(sep_r.center().x, sep_r.bottom()),
                            ],
                            Stroke::new(1.0, hairline),
                        );

                        let left_max_w = ui.available_width().max(40.0);
                        let should_scroll_active =
                            !showing_docked_preview && self.last_scrolled_tab != Some(active_sid);
                        if !showing_docked_preview {
                            self.last_scrolled_tab = Some(active_sid);
                        }
                        ui.allocate_ui_with_layout(
                            egui::vec2(left_max_w, 40.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add_space(8.0);
                                if docked_preview {
                                    let mut prev_label = self
                                        .preview_path
                                        .as_ref()
                                        .and_then(|p| p.file_name())
                                        .map(|n| n.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| {
                                            tr(self.settings.locale, TextKey::FilePreview)
                                                .to_string()
                                        });
                                    if self.editor_dirty {
                                        prev_label.push_str(" *");
                                    }
                                    let prev_tip = self
                                        .preview_path
                                        .as_ref()
                                        .map(|p| p.to_string_lossy().into_owned())
                                        .unwrap_or_else(|| prev_label.clone());
                                    let ext = self
                                        .preview_path
                                        .as_ref()
                                        .and_then(|p| p.extension())
                                        .and_then(|e| e.to_str())
                                        .unwrap_or("")
                                        .to_ascii_lowercase();
                                    let prev_icon = if ext == "md" || ext == "txt" {
                                        Icon::FileText
                                    } else {
                                        Icon::FileCode
                                    };
                                    let p_font = if showing_docked_preview {
                                        font_semibold(11.0)
                                    } else {
                                        egui::FontId::proportional(11.0)
                                    };
                                    let max_label_w = (left_max_w * 0.42).clamp(48.0, 110.0);
                                    let galley = ui.painter().layout_no_wrap(
                                        prev_label.clone(),
                                        p_font.clone(),
                                        INK_PRIMARY,
                                    );
                                    let label_w = galley.size().x.min(max_label_w);
                                    let pill_w = 8.0 + 12.0 + 5.0 + label_w + 8.0;
                                    let (pill_rect, pill_resp) = ui.allocate_exact_size(
                                        egui::vec2(pill_w, 26.0),
                                        egui::Sense::click(),
                                    );
                                    let hovered = pill_resp.hovered();
                                    let (p_fill, p_stroke) = if showing_docked_preview {
                                        (
                                            Color32::from_rgba_unmultiplied(18, 92, 114, 185),
                                            Stroke::new(
                                                1.0,
                                                Color32::from_rgba_unmultiplied(46, 216, 243, 125),
                                            ),
                                        )
                                    } else if hovered {
                                        (
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                                            Stroke::new(
                                                1.0,
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                                            ),
                                        )
                                    } else {
                                        (
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 7),
                                            Stroke::new(
                                                1.0,
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 13),
                                            ),
                                        )
                                    };
                                    ui.painter().rect(
                                        pill_rect,
                                        CornerRadius::same(7),
                                        p_fill,
                                        p_stroke,
                                        egui::StrokeKind::Inside,
                                    );
                                    let icon_rect = egui::Rect::from_center_size(
                                        egui::pos2(pill_rect.left() + 14.0, pill_rect.center().y),
                                        egui::vec2(12.0, 12.0),
                                    );
                                    let icon_col = if showing_docked_preview {
                                        ACCENT_CYAN
                                    } else if hovered {
                                        INK_SECONDARY
                                    } else {
                                        INK_MUTED
                                    };
                                    crate::ui::icons::paint_icon(
                                        ui.painter(),
                                        icon_rect,
                                        prev_icon,
                                        icon_col,
                                    );
                                    let text_col = if showing_docked_preview {
                                        INK_PRIMARY
                                    } else if hovered {
                                        INK_SECONDARY
                                    } else {
                                        INK_MUTED
                                    };
                                    let mut job = egui::text::LayoutJob::single_section(
                                        prev_label,
                                        egui::TextFormat {
                                            font_id: p_font,
                                            color: text_col,
                                            ..Default::default()
                                        },
                                    );
                                    job.wrap.max_width = label_w;
                                    job.wrap.max_rows = 1;
                                    job.wrap.overflow_character = Some('…');
                                    let g = ui.painter().layout_job(job);
                                    ui.painter().galley(
                                        egui::pos2(
                                            pill_rect.left() + 25.0,
                                            pill_rect.center().y - g.size().y * 0.5,
                                        ),
                                        g,
                                        text_col,
                                    );
                                    if pill_resp.on_hover_text(&prev_tip).clicked() {
                                        self.docked_preview_active = true;
                                    }

                                    ui.add_space(4.0);
                                    let (psep_r, _) = ui.allocate_exact_size(
                                        egui::vec2(3.0, 16.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().line_segment(
                                        [
                                            egui::pos2(psep_r.center().x, psep_r.top()),
                                            egui::pos2(psep_r.center().x, psep_r.bottom()),
                                        ],
                                        Stroke::new(1.0, hairline),
                                    );
                                    ui.add_space(4.0);
                                }

                                let scroll_w = (ui.available_width() - 6.0).max(32.0);
                                let scroll_out = egui::ScrollArea::horizontal()
                                    .id_salt("terminal_tabs_scroll")
                                    .max_width(scroll_w)
                                    .auto_shrink([false, true])
                                    .scroll_bar_visibility(
                                        egui::scroll_area::ScrollBarVisibility::AlwaysHidden,
                                    )
                                    .show(ui, |ui| {
                                        ui.set_height(40.0);
                                        ui.horizontal_centered(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            let tab_items: Vec<(u64, String, String, bool, bool)> =
                                                self.terminals
                                                    .sessions
                                                    .iter()
                                                    .filter(|s| Some(s.project_id) == selected_id)
                                                    .enumerate()
                                                    .map(|(idx, s)| {
                                                        let label = tab_display_label(
                                                            s.custom_title.as_deref(),
                                                            &s.agent_id,
                                                            idx,
                                                        );
                                                        let tip = match &s.external_session_id {
                                                            Some(id_str) => {
                                                                let short =
                                                                    &id_str[..id_str.len().min(8)];
                                                                format!(
                                                                    "{} · {} · Session: {short}",
                                                                    s.project_name, s.agent_label
                                                                )
                                                            }
                                                            None => format!(
                                                                "{} · {}",
                                                                s.project_name, s.agent_label
                                                            ),
                                                        };
                                                        (
                                                            s.id,
                                                            label,
                                                            tip,
                                                            s.alive,
                                                            s.has_unread_output,
                                                        )
                                                    })
                                                    .collect();

                                            let mut reorder_swap: Option<(u64, u64)> = None;
                                            let mut commit_rename: Option<(u64, Option<String>)> =
                                                None;
                                            let mut cancel_rename = false;
                                            let hover_ptr = ctx
                                                .input(|i| i.pointer.hover_pos())
                                                .unwrap_or(egui::Pos2::new(-1.0, -1.0));

                                            for (sid, label, tip, alive, unread) in tab_items {
                                                let is_active =
                                                    !showing_docked_preview && active_sid == sid;
                                                let is_renaming = matches!(
                                                    &self.renaming_tab,
                                                    Some((rid, _)) if *rid == sid
                                                );
                                                let tab_id =
                                                    ui.make_persistent_id(("term_pill_tab", sid));

                                                let font = if is_active {
                                                    font_semibold(11.0)
                                                } else {
                                                    egui::FontId::proportional(11.0)
                                                };
                                                let max_label_w = 104.0;
                                                let galley = ui.painter().layout_no_wrap(
                                                    label.clone(),
                                                    font.clone(),
                                                    INK_PRIMARY,
                                                );
                                                let label_w = if is_renaming {
                                                    88.0
                                                } else {
                                                    galley.size().x.min(max_label_w)
                                                };
                                                let close_slot = if is_active { 18.0 } else { 14.0 };
                                                let pill_w = 9.0
                                                    + 5.0
                                                    + 5.0
                                                    + label_w
                                                    + 3.0
                                                    + close_slot
                                                    + 6.0;
                                                let (pill_rect, _) = ui.allocate_exact_size(
                                                    egui::vec2(pill_w, 26.0),
                                                    egui::Sense::hover(),
                                                );
                                                let tab_resp = if is_renaming {
                                                    ui.interact(
                                                        pill_rect,
                                                        tab_id,
                                                        egui::Sense::hover(),
                                                    )
                                                } else {
                                                    ui.interact(
                                                        pill_rect,
                                                        tab_id,
                                                        egui::Sense::click_and_drag(),
                                                    )
                                                };
                                                if is_active && should_scroll_active {
                                                    tab_resp.scroll_to_me(Some(egui::Align::Center));
                                                }

                                                let close_rect = egui::Rect::from_center_size(
                                                    egui::pos2(
                                                        pill_rect.right() - 6.0 - close_slot * 0.5,
                                                        pill_rect.center().y,
                                                    ),
                                                    egui::vec2(14.0, 14.0),
                                                );
                                                let close_id =
                                                    ui.make_persistent_id(("term_pill_close", sid));
                                                let hovered_pill = ui
                                                    .clip_rect()
                                                    .contains(hover_ptr)
                                                    && pill_rect.contains(hover_ptr);
                                                let show_close =
                                                    is_active || hovered_pill || is_renaming;
                                                let close_resp = if show_close {
                                                    Some(ui.interact(
                                                        close_rect,
                                                        close_id,
                                                        egui::Sense::click(),
                                                    ))
                                                } else {
                                                    None
                                                };

                                                let hovered = tab_resp.hovered()
                                                    || close_resp
                                                        .as_ref()
                                                        .is_some_and(|r| r.hovered());
                                                let is_drop_target = self
                                                    .dragging_tab
                                                    .is_some_and(|d| d != sid)
                                                    && hovered_pill;

                                                let (pill_fill, pill_stroke) = if is_active {
                                                    (
                                                        Color32::from_rgba_unmultiplied(
                                                            18, 92, 114, 185,
                                                        ),
                                                        Stroke::new(
                                                            1.0,
                                                            Color32::from_rgba_unmultiplied(
                                                                46, 216, 243, 125,
                                                            ),
                                                        ),
                                                    )
                                                } else if hovered {
                                                    (
                                                        Color32::from_rgba_unmultiplied(
                                                            255, 255, 255, 20,
                                                        ),
                                                        Stroke::new(
                                                            1.0,
                                                            Color32::from_rgba_unmultiplied(
                                                                255, 255, 255, 30,
                                                            ),
                                                        ),
                                                    )
                                                } else {
                                                    (
                                                        Color32::from_rgba_unmultiplied(
                                                            255, 255, 255, 7,
                                                        ),
                                                        Stroke::new(
                                                            1.0,
                                                            Color32::from_rgba_unmultiplied(
                                                                255, 255, 255, 13,
                                                            ),
                                                        ),
                                                    )
                                                };
                                                let pill_stroke = if is_drop_target {
                                                    Stroke::new(1.5, ACCENT_CYAN)
                                                } else {
                                                    pill_stroke
                                                };
                                                ui.painter().rect(
                                                    pill_rect,
                                                    CornerRadius::same(7),
                                                    pill_fill,
                                                    pill_stroke,
                                                    egui::StrokeKind::Inside,
                                                );

                                                let dot_center = egui::pos2(
                                                    pill_rect.left() + 11.5,
                                                    pill_rect.center().y,
                                                );
                                                let dot_col = if !alive {
                                                    STATUS_ROSE
                                                } else if is_active {
                                                    ACCENT_CYAN
                                                } else if unread {
                                                    Color32::from_rgba_unmultiplied(
                                                        251, 191, 36, 225,
                                                    )
                                                } else {
                                                    Color32::from_rgba_unmultiplied(
                                                        148, 163, 184, 95,
                                                    )
                                                };
                                                if is_active && alive {
                                                    ui.painter().circle_filled(
                                                        dot_center,
                                                        4.2,
                                                        Color32::from_rgba_unmultiplied(
                                                            46, 216, 243, 45,
                                                        ),
                                                    );
                                                }
                                                ui.painter().circle_filled(
                                                    dot_center,
                                                    if is_active { 2.5 } else { 2.2 },
                                                    dot_col,
                                                );

                                                let text_rect = egui::Rect::from_min_max(
                                                    egui::pos2(
                                                        pill_rect.left() + 19.0,
                                                        pill_rect.top(),
                                                    ),
                                                    egui::pos2(
                                                        close_rect.left() - 2.0,
                                                        pill_rect.bottom(),
                                                    ),
                                                );
                                                if is_renaming {
                                                    if let Some((_, ref mut buf)) =
                                                        self.renaming_tab
                                                    {
                                                        let mut child_ui = ui.new_child(
                                                            egui::UiBuilder::new()
                                                                .max_rect(text_rect)
                                                                .layout(
                                                                    egui::Layout::left_to_right(
                                                                        egui::Align::Center,
                                                                    ),
                                                                ),
                                                        );
                                                        let ed_resp = child_ui.add(
                                                            egui::TextEdit::singleline(buf)
                                                                .id_salt("tab_rename_input")
                                                                .font(font_semibold(11.0))
                                                                .desired_width(label_w)
                                                                .frame(egui::Frame::NONE),
                                                        );
                                                        if self.rename_needs_focus {
                                                            ed_resp.request_focus();
                                                            self.rename_needs_focus = false;
                                                        }
                                                        let esc = ctx.input(|i| {
                                                            i.key_pressed(egui::Key::Escape)
                                                        });
                                                        let enter = ctx.input(|i| {
                                                            i.key_pressed(egui::Key::Enter)
                                                        });
                                                        if esc {
                                                            cancel_rename = true;
                                                        } else if enter || ed_resp.lost_focus() {
                                                            let cleaned = buf.trim().to_string();
                                                            commit_rename = Some((
                                                                sid,
                                                                (!cleaned.is_empty())
                                                                    .then_some(cleaned),
                                                            ));
                                                        }
                                                    }
                                                } else {
                                                    let text_col = if is_active {
                                                        INK_PRIMARY
                                                    } else if hovered {
                                                        INK_SECONDARY
                                                    } else {
                                                        INK_MUTED
                                                    };
                                                    let mut job =
                                                        egui::text::LayoutJob::single_section(
                                                            label.clone(),
                                                            egui::TextFormat {
                                                                font_id: font,
                                                                color: text_col,
                                                                ..Default::default()
                                                            },
                                                        );
                                                    job.wrap.max_width = label_w;
                                                    job.wrap.max_rows = 1;
                                                    job.wrap.overflow_character = Some('…');
                                                    let g = ui.painter().layout_job(job);
                                                    ui.painter().galley(
                                                        egui::pos2(
                                                            text_rect.left(),
                                                            pill_rect.center().y - g.size().y * 0.5,
                                                        ),
                                                        g,
                                                        text_col,
                                                    );
                                                }

                                                let mut close_clicked = false;
                                                if let Some(cr) = close_resp {
                                                    if cr.hovered() {
                                                        ui.painter().rect_filled(
                                                            close_rect,
                                                            CornerRadius::same(4),
                                                            Color32::from_rgba_unmultiplied(
                                                                255, 255, 255, 28,
                                                            ),
                                                        );
                                                    }
                                                    let close_col = if cr.hovered() {
                                                        INK_PRIMARY
                                                    } else if is_active {
                                                        INK_SECONDARY
                                                    } else {
                                                        INK_MUTED
                                                    };
                                                    crate::ui::icons::paint_icon(
                                                        ui.painter(),
                                                        close_rect.shrink(3.2),
                                                        Icon::Close,
                                                        close_col,
                                                    );
                                                    close_clicked = cr
                                                        .on_hover_text(tr(
                                                            self.settings.locale,
                                                            TextKey::CloseTab,
                                                        ))
                                                        .clicked();
                                                }

                                                if close_clicked {
                                                    out.closed_from_panel.push(sid);
                                                } else if !is_renaming {
                                                    if tab_resp.drag_started_by(
                                                        egui::PointerButton::Primary,
                                                    ) {
                                                        self.dragging_tab = Some(sid);
                                                    }
                                                    if tab_resp.drag_stopped() {
                                                        self.dragging_tab = None;
                                                    }
                                                    if is_drop_target
                                                        && ctx.input(|i| i.pointer.any_released())
                                                    {
                                                        if let Some(from_sid) =
                                                            self.dragging_tab.take()
                                                        {
                                                            reorder_swap = Some((from_sid, sid));
                                                        }
                                                    }
                                                    let tab_resp = tab_resp.on_hover_text(&tip);
                                                    if tab_resp
                                                        .clicked_by(egui::PointerButton::Middle)
                                                    {
                                                        out.closed_from_panel.push(sid);
                                                    } else if tab_resp.double_clicked() {
                                                        let cur = self
                                                            .terminals
                                                            .get(sid)
                                                            .and_then(|s| s.custom_title.clone())
                                                            .unwrap_or(label);
                                                        self.renaming_tab = Some((sid, cur));
                                                        self.rename_needs_focus = true;
                                                    } else if tab_resp.clicked() {
                                                        self.docked_preview_active = false;
                                                        self.focused_terminal = Some(sid);
                                                        if let Some(sess) =
                                                            self.terminals.get_mut(sid)
                                                        {
                                                            sess.has_unread_output = false;
                                                        }
                                                        ctx.memory_mut(|m| {
                                                            if let Some(f) = m.focused() {
                                                                m.surrender_focus(f);
                                                            }
                                                        });
                                                        self.persist_session();
                                                    }
                                                }
                                            }

                                            if cancel_rename {
                                                self.renaming_tab = None;
                                            } else if let Some((sid, new_title)) = commit_rename {
                                                self.renaming_tab = None;
                                                if let Some(sess) = self.terminals.get_mut(sid) {
                                                    sess.custom_title = new_title;
                                                }
                                                self.persist_session();
                                            }
                                            if let (Some(pid), Some((from_s, to_s))) =
                                                (selected_id, reorder_swap)
                                            {
                                                let ids: Vec<(u64, i64)> = self
                                                    .terminals
                                                    .sessions
                                                    .iter()
                                                    .map(|s| (s.id, s.project_id))
                                                    .collect();
                                                if let Some((i, j)) = reorder_tab_positions(
                                                    &ids, pid, from_s, to_s,
                                                ) {
                                                    self.terminals.sessions.swap(i, j);
                                                    self.persist_session();
                                                }
                                            }
                                        });
                                    });
                                let view_r = scroll_out.inner_rect;
                                let content_w = scroll_out.content_size.x;
                                let off_x = scroll_out.state.offset.x;
                                let fade_bg = Color32::from_rgba_unmultiplied(
                                    card_fill.r(),
                                    card_fill.g(),
                                    card_fill.b(),
                                    220,
                                );
                                if off_x > 1.0 {
                                    let lr = egui::Rect::from_min_max(
                                        view_r.left_top(),
                                        egui::pos2(view_r.left() + 14.0, view_r.bottom()),
                                    );
                                    let mut mesh = egui::Mesh::default();
                                    mesh.colored_vertex(lr.left_top(), fade_bg);
                                    mesh.colored_vertex(lr.right_top(), Color32::TRANSPARENT);
                                    mesh.colored_vertex(lr.right_bottom(), Color32::TRANSPARENT);
                                    mesh.colored_vertex(lr.left_bottom(), fade_bg);
                                    mesh.add_triangle(0, 1, 2);
                                    mesh.add_triangle(0, 2, 3);
                                    ui.painter().add(egui::Shape::mesh(mesh));
                                }
                                if content_w > view_r.width() + off_x + 1.0 {
                                    let rr = egui::Rect::from_min_max(
                                        egui::pos2(view_r.right() - 16.0, view_r.top()),
                                        view_r.right_bottom(),
                                    );
                                    let mut mesh = egui::Mesh::default();
                                    mesh.colored_vertex(rr.left_top(), Color32::TRANSPARENT);
                                    mesh.colored_vertex(rr.right_top(), fade_bg);
                                    mesh.colored_vertex(rr.right_bottom(), fade_bg);
                                    mesh.colored_vertex(rr.left_bottom(), Color32::TRANSPARENT);
                                    mesh.add_triangle(0, 1, 2);
                                    mesh.add_triangle(0, 2, 3);
                                    ui.painter().add(egui::Shape::mesh(mesh));
                                }
                            },
                        );
                    },
                );
                let br = bar_resp.response.rect;
                ui.painter().line_segment(
                    [
                        egui::pos2(br.left(), br.bottom()),
                        egui::pos2(br.right(), br.bottom()),
                    ],
                    Stroke::new(1.0, hairline),
                );

                if showing_docked_preview {
                    let mut behavior = WorkbenchBehavior {
                        locale: self.settings.locale,
                        preview_path: self.preview_path.as_ref(),
                        preview: self.preview.as_ref(),
                        preview_word_wrap: self.settings.preview_word_wrap,
                        editing_preview: &mut self.editing_preview,
                        editor_buffer: &mut self.editor_buffer,
                        editor_dirty: &mut self.editor_dirty,
                        md_cache: &mut self.md_cache,
                        preview_texture: self.preview_texture.as_ref(),
                        preview_media_error: self.preview_media_error.as_deref(),
                        media_player: &mut self.media_player,
                        media_volume: &mut self.settings.media_volume,
                        volume_changed: false,
                        request_video_frame: false,
                        model_viewer: &mut self.model_viewer,
                        pdf_viewer: &mut self.pdf_viewer,
                        web_preview: &mut self.web_preview,
                        terminals: &mut self.terminals,
                        focused_terminal: &mut self.focused_terminal,
                        request_preview_reload: false,
                        request_preview_save: false,
                        request_preview_close: false,
                        pinned_previews: &self.pinned_previews,
                        open_preview_tab: None,
                        toggle_pin_preview: None,
                        close_preview_tab: None,
                        open_preview_path: None,
                        close_sessions: Vec::new(),
                    };
                    behavior.show_preview(ui);
                    out.reload = behavior.request_preview_reload;
                    out.save = behavior.request_preview_save;
                    out.close_preview = behavior.request_preview_close;
                    out.open_preview_tab = behavior.open_preview_tab;
                    out.toggle_pin_preview = behavior.toggle_pin_preview;
                    out.close_preview_tab = behavior.close_preview_tab;
                    out.volume_changed |= behavior.volume_changed;
                    out.request_video_frame |= behavior.request_video_frame;
                    out.request_pdf_page = self.pdf_viewer.requested_page.take();
                } else if let Some(sid) = self.focused_terminal {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .show(ui, |ui| {
                            let mut behavior = WorkbenchBehavior {
                                locale: self.settings.locale,
                                preview_path: self.preview_path.as_ref(),
                                preview: self.preview.as_ref(),
                                preview_word_wrap: self.settings.preview_word_wrap,
                                editing_preview: &mut self.editing_preview,
                                editor_buffer: &mut self.editor_buffer,
                                editor_dirty: &mut self.editor_dirty,
                                md_cache: &mut self.md_cache,
                                preview_texture: self.preview_texture.as_ref(),
                                preview_media_error: self.preview_media_error.as_deref(),
                                media_player: &mut self.media_player,
                                media_volume: &mut self.settings.media_volume,
                                volume_changed: false,
                                request_video_frame: false,
                                model_viewer: &mut self.model_viewer,
                                pdf_viewer: &mut self.pdf_viewer,
                                web_preview: &mut self.web_preview,
                                terminals: &mut self.terminals,
                                focused_terminal: &mut self.focused_terminal,
                                request_preview_reload: false,
                                request_preview_save: false,
                                request_preview_close: false,
                                pinned_previews: &self.pinned_previews,
                                open_preview_tab: None,
                                toggle_pin_preview: None,
                                close_preview_tab: None,
                                open_preview_path: None,
                                close_sessions: Vec::new(),
                            };
                            behavior.show_terminal(ui, sid, Color32::TRANSPARENT);
                            out.closed_from_panel.extend(behavior.close_sessions);
                            if let Some(path) = behavior.open_preview_path {
                                out.open_from_terminal = Some(path);
                            }
                        });
                }
            });
        paint_gloss_overlay(
            ui.painter(),
            term_card.response.rect,
            self.settings.glass_gloss * if showing_docked_preview { 0.35 } else { 0.45 },
        );
        term_card.response.rect
    }
}

fn reset_window_layout(ctx: &egui::Context) {
    use egui::containers::panel::PanelState;
    for panel_id in ["sidebar_zone", "terminal_panel"] {
        ctx.data_mut(|d| d.remove::<PanelState>(egui::Id::new(panel_id)));
    }
    let size = egui::vec2(1280.0, 800.0);
    ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
    // shortcut: centers on the primary monitor's coordinate space; multi-monitor offsets ignored.
    if let Some(monitor) = ctx.input(|i| i.viewport().monitor_size) {
        let pos = ((monitor - size) * 0.5).max(egui::Vec2::ZERO);
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos.to_pos2()));
    }
    ctx.request_repaint();
}

fn take_pending_terminals_for_project(
    pending: &mut Vec<SavedTerminal>,
    project_id: i64,
) -> Vec<SavedTerminal> {
    let mut taken = Vec::new();
    let mut remaining = Vec::with_capacity(pending.len());
    for item in pending.drain(..) {
        if item.project_id == project_id {
            taken.push(item);
        } else {
            remaining.push(item);
        }
    }
    *pending = remaining;
    taken
}

fn active_terminal_for_project(
    sessions: impl DoubleEndedIterator<Item = (u64, i64)> + Clone,
    selected_id: Option<i64>,
    current: Option<u64>,
) -> Option<u64> {
    if let Some(cid) = current {
        if sessions
            .clone()
            .any(|(sid, pid)| sid == cid && Some(pid) == selected_id)
        {
            return Some(cid);
        }
    }
    sessions
        .rev()
        .find(|(_, pid)| Some(*pid) == selected_id)
        .map(|(sid, _)| sid)
}

fn tab_display_label(
    custom_title: Option<&str>,
    agent_id: &str,
    index_in_project: usize,
) -> String {
    if let Some(t) = custom_title.map(str::trim).filter(|t| !t.is_empty()) {
        t.to_string()
    } else {
        format!("{agent_id} #{}", index_in_project + 1)
    }
}

fn cycle_tab_id(visible_ids: &[u64], active_id: u64, delta: isize) -> Option<u64> {
    if visible_ids.is_empty() {
        return None;
    }
    let pos = visible_ids
        .iter()
        .position(|&id| id == active_id)
        .unwrap_or(0) as isize;
    let len = visible_ids.len() as isize;
    let next = (pos + delta).rem_euclid(len) as usize;
    visible_ids.get(next).copied()
}

fn reorder_tab_positions(
    sessions: &[(u64, i64)],
    project_id: i64,
    from_sid: u64,
    to_sid: u64,
) -> Option<(usize, usize)> {
    if from_sid == to_sid {
        return None;
    }
    let from = sessions
        .iter()
        .position(|&(sid, pid)| sid == from_sid && pid == project_id)?;
    let to = sessions
        .iter()
        .position(|&(sid, pid)| sid == to_sid && pid == project_id)?;
    Some((from, to))
}

fn tab_bar_icon_button(ui: &mut egui::Ui, icon: Icon, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
    let (bg, border, col) = if resp.hovered() {
        (
            Color32::from_rgba_unmultiplied(255, 255, 255, 26),
            Color32::from_rgba_unmultiplied(255, 255, 255, 42),
            INK_PRIMARY,
        )
    } else {
        (
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
            Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            INK_SECONDARY,
        )
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        bg,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    crate::ui::icons::paint_icon(ui.painter(), rect.shrink(6.5), icon, col);
    resp.on_hover_text(tooltip)
}

fn settings_hairline(ui: &mut egui::Ui, pad_y: f32) {
    ui.add_space(pad_y);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(r.left(), r.center().y),
            egui::pos2(r.right(), r.center().y),
        ],
        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
    );
    ui.add_space(pad_y);
}

fn settings_slider(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> bool {
    let min = *range.start();
    let max = *range.end();
    let w = ui.available_width();
    ui.allocate_ui_with_layout(
        egui::vec2(w, 16.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(RichText::new(label).size(11.5).color(INK_SECONDARY));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{}%", (*value * 100.0).round() as u32))
                        .font(egui::FontId::monospace(11.0))
                        .color(INK_PRIMARY),
                );
            });
        },
    );
    ui.add_space(4.0);

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::click_and_drag());
    let mut changed = false;
    let pad_x = 6.0;
    let track_left = rect.left() + pad_x;
    let track_right = rect.right() - pad_x;
    let track_w = (track_right - track_left).max(1.0);
    if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
        let px = resp.interact_pointer_pos().unwrap().x;
        let t = ((px - track_left) / track_w).clamp(0.0, 1.0);
        let next = min + t * (max - min);
        if (next - *value).abs() > f32::EPSILON {
            *value = next;
            changed = true;
        }
    }
    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let t = ((*value - min) / (max - min).max(1e-5)).clamp(0.0, 1.0);
    let cy = rect.center().y;
    let thumb_x = track_left + t * track_w;
    let track_rect = egui::Rect::from_min_max(
        egui::pos2(track_left, cy - 2.0),
        egui::pos2(track_right, cy + 2.0),
    );
    ui.painter().rect_filled(
        track_rect,
        CornerRadius::same(99),
        Color32::from_rgba_unmultiplied(255, 255, 255, 22),
    );
    let active_rect = egui::Rect::from_min_max(
        egui::pos2(track_left, cy - 2.0),
        egui::pos2(thumb_x.max(track_left), cy + 2.0),
    );
    ui.painter().rect_filled(
        active_rect,
        CornerRadius::same(99),
        Color32::from_rgba_unmultiplied(46, 216, 243, 200),
    );
    let hot = resp.hovered() || resp.dragged();
    let thumb_pos = egui::pos2(thumb_x, cy);
    if hot {
        ui.painter().circle_filled(
            thumb_pos,
            9.5,
            Color32::from_rgba_unmultiplied(46, 216, 243, 45),
        );
    }
    ui.painter()
        .circle_filled(thumb_pos, if hot { 6.5 } else { 5.5 }, INK_PRIMARY);
    ui.painter()
        .circle_stroke(thumb_pos, if hot { 6.5 } else { 5.5 }, Stroke::new(1.5, ACCENT_CYAN));
    changed
}

fn settings_toggle_switch(ui: &mut egui::Ui, label: &str, on: &mut bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), egui::Sense::click());
    let mut changed = false;
    if resp.clicked() {
        *on = !*on;
        changed = true;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(255, 255, 255, 10),
        );
    }
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        egui::FontId::proportional(11.5),
        INK_PRIMARY,
    );
    ui.painter().galley(
        egui::pos2(rect.left() + 2.0, rect.center().y - galley.size().y * 0.5),
        galley,
        INK_PRIMARY,
    );

    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let switch_rect = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 18.0, rect.center().y),
        egui::vec2(34.0, 18.0),
    );
    let lerp_u8 = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    let track_fill = Color32::from_rgba_unmultiplied(
        lerp_u8(255, 34),
        lerp_u8(255, 184),
        lerp_u8(255, 212),
        lerp_u8(24, 220),
    );
    let track_stroke = Color32::from_rgba_unmultiplied(
        lerp_u8(255, 46),
        lerp_u8(255, 216),
        lerp_u8(255, 243),
        lerp_u8(36, 150),
    );
    ui.painter().rect(
        switch_rect,
        CornerRadius::same(99),
        track_fill,
        Stroke::new(1.0, track_stroke),
        egui::StrokeKind::Inside,
    );
    let knob_x = switch_rect.left() + 9.0 + (switch_rect.width() - 18.0) * t;
    ui.painter()
        .circle_filled(egui::pos2(knob_x, switch_rect.center().y), 6.5, INK_PRIMARY);
    changed
}

fn settings_segmented_glow(
    ui: &mut egui::Ui,
    label: &str,
    current: &mut GlowAnimationMode,
    locale: crate::state::Locale,
) -> bool {
    ui.label(RichText::new(label).size(11.5).color(INK_SECONDARY));
    ui.add_space(5.0);
    let mut changed = false;
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(11, 13, 19, 150))
        .stroke(Stroke::new(
            1.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 18),
        ))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(3))
        .show(ui, |ui| {
            let inner_w = ui.available_width();
            let seg_w = ((inner_w - 4.0) / 3.0).max(24.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (mode, key) in [
                    (GlowAnimationMode::Off, TextKey::GlowAnimOff),
                    (GlowAnimationMode::Eco, TextKey::GlowAnimEco),
                    (GlowAnimationMode::Full, TextKey::GlowAnimFull),
                ] {
                    let active = *current == mode;
                    let (r, resp) =
                        ui.allocate_exact_size(egui::vec2(seg_w, 24.0), egui::Sense::click());
                    if resp.clicked() && !active {
                        *current = mode;
                        changed = true;
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let (fill, stroke, text_col, font) = if active {
                        (
                            Color32::from_rgba_unmultiplied(18, 92, 114, 195),
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 216, 243, 135)),
                            INK_PRIMARY,
                            font_semibold(11.0),
                        )
                    } else if resp.hovered() {
                        (
                            Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                            Stroke::NONE,
                            INK_SECONDARY,
                            egui::FontId::proportional(11.0),
                        )
                    } else {
                        (
                            Color32::TRANSPARENT,
                            Stroke::NONE,
                            INK_MUTED,
                            egui::FontId::proportional(11.0),
                        )
                    };
                    ui.painter().rect(
                        r,
                        CornerRadius::same(6),
                        fill,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                    let galley = ui.painter().layout_no_wrap(
                        tr(locale, key).to_string(),
                        font,
                        text_col,
                    );
                    ui.painter().galley(
                        egui::pos2(
                            r.center().x - galley.size().x * 0.5,
                            r.center().y - galley.size().y * 0.5,
                        ),
                        galley,
                        text_col,
                    );
                }
            });
        });
    changed
}

fn top_icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    fill: Color32,
    border: Color32,
    tooltip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let bg = if resp.hovered() {
        Color32::from_rgb(0x36, 0x3b, 0x49)
    } else {
        fill
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(RADIUS_CONTROL),
        bg,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let col = if resp.hovered() {
        INK_PRIMARY
    } else {
        INK_SECONDARY
    };
    crate::ui::icons::paint_icon(ui.painter(), rect.shrink(6.5), icon, col);
    resp.on_hover_text(tooltip)
}

#[cfg(test)]
fn attach_terminal_to_tree(tree: &mut Tree<Pane>, term_tile: egui_tiles::TileId) {
    // Reuse an existing Tabs container that already holds an AI terminal.
    let existing_tabs = tree.tiles.iter().find_map(|(id, tile)| {
        if let egui_tiles::Tile::Container(egui_tiles::Container::Tabs(tabs)) = tile {
            let has_term = tabs.children.iter().any(|child_id| {
                matches!(
                    tree.tiles.get(*child_id),
                    Some(egui_tiles::Tile::Pane(Pane::AiTerminal { .. }))
                )
            });
            if has_term {
                return Some(*id);
            }
        }
        None
    });

    if let Some(tabs_id) = existing_tabs {
        if let Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(tabs))) =
            tree.tiles.get_mut(tabs_id)
        {
            tabs.add_child(term_tile);
            tabs.set_active(term_tile);
        }
        return;
    }

    let term_tabs = tree.tiles.insert_tab_tile(vec![term_tile]);
    let Some(root) = tree.root else {
        tree.root = Some(term_tabs);
        return;
    };
    let split = tree.tiles.insert_horizontal_tile(vec![root, term_tabs]);
    tree.root = Some(split);
}

fn remove_terminal_tile(tree: &mut Tree<Pane>, session_id: u64) {
    let target = tree.tiles.iter().find_map(|(id, tile)| {
        if matches!(
            tile,
            egui_tiles::Tile::Pane(Pane::AiTerminal { session_id: sid }) if *sid == session_id
        ) {
            Some(*id)
        } else {
            None
        }
    });
    if let Some(tile_id) = target {
        tree.remove_recursively(tile_id);
        tree.simplify(&egui_tiles::SimplificationOptions::default());
    }
}

pub fn pick_startup_file(root: &std::path::Path) -> Option<PathBuf> {
    const CANDIDATES: &[&str] = &[
        "src/main.rs",
        "src/app.rs",
        "src/lib.rs",
        "README.md",
        "Cargo.toml",
        "package.json",
    ];
    for rel in CANDIDATES {
        let p = root.join(rel);
        if p.is_file() {
            return Some(p);
        }
    }
    crate::explorer::list_dir(root)
        .ok()?
        .into_iter()
        .find(|e| {
            !e.is_dir
                && !e.name.starts_with('.')
                && matches!(
                    crate::explorer::load_preview(&e.path),
                    PreviewContent::Text { .. } | PreviewContent::Markdown { .. }
                )
        })
        .map(|e| e.path)
}

/// Drains pending git badge updates. Returns `true` when the worker disconnected and cleared `git_rx`.
fn drain_git_rx(
    git_rx: &mut Option<mpsc::Receiver<(i64, Option<GitBadge>)>>,
    git_badges: &mut HashMap<i64, GitBadge>,
) -> bool {
    let Some(rx) = git_rx.as_ref() else {
        return false;
    };
    let mut disconnected = false;
    loop {
        match rx.try_recv() {
            Ok((id, Some(badge))) => {
                git_badges.insert(id, badge);
            }
            Ok((id, None)) => {
                git_badges.remove(&id);
            }
            Err(mpsc::TryRecvError::Empty) => break,
            Err(mpsc::TryRecvError::Disconnected) => {
                disconnected = true;
                break;
            }
        }
    }
    if disconnected {
        *git_rx = None;
    }
    disconnected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_window_layout_restores_default_panel_widths() {
        let ctx = egui::Context::default();
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut width = 0.0;
        let frame = |ctx: &egui::Context, width: &mut f32| {
            let _ = ctx.run_ui(input(), |ui| {
                let r = egui::Panel::left("sidebar_zone")
                    .default_size(240.0)
                    .resizable(true)
                    .show(ui, |ui| {
                        ui.allocate_space(ui.available_size());
                    });
                *width = r.response.rect.width();
            });
        };
        frame(&ctx, &mut width);
        let default_w = width;
        ctx.data_mut(|d| {
            d.insert_persisted(
                egui::Id::new("sidebar_zone"),
                egui::containers::panel::PanelState {
                    outer_rect: egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(500.0, 800.0),
                    ),
                },
            )
        });
        frame(&ctx, &mut width);
        assert!(
            width > default_w + 100.0,
            "user-resized width should stick: {width}"
        );
        reset_window_layout(&ctx);
        frame(&ctx, &mut width);
        assert!(
            (width - default_w).abs() < 1.0,
            "reset should restore {default_w}, got {width}"
        );
    }

    #[test]
    fn recovers_swallowed_cmd_v_from_orphan_release_only() {
        let key = |pressed| egui::Event::Key {
            key: egui::Key::V,
            physical_key: Some(egui::Key::V),
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut st = PasteKeyState::default();

        // Image clipboard: press swallowed, only release arrives -> inject press.
        let mut evs = vec![key(false)];
        recover_swallowed_paste(&mut evs, &mut st);
        assert_eq!(evs.len(), 2);
        assert!(
            matches!(evs[0], egui::Event::Key { pressed: true, modifiers, .. } if modifiers.command)
        );

        // Text clipboard: Paste in an earlier frame, release later -> no injection.
        let mut evs = vec![egui::Event::Paste("hi".into())];
        recover_swallowed_paste(&mut evs, &mut st);
        let mut evs = vec![key(false)];
        recover_swallowed_paste(&mut evs, &mut st);
        assert_eq!(evs.len(), 1);

        // Plain 'v' typing -> no injection.
        let mut evs = vec![key(true), key(false)];
        recover_swallowed_paste(&mut evs, &mut st);
        assert_eq!(evs.len(), 2);
    }

    #[test]
    fn pick_startup_file_follows_priority_order() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        std::fs::create_dir(&src).unwrap();
        std::fs::write(dir.path().join("notes.txt"), "hi").unwrap();
        std::fs::write(dir.path().join("README.md"), "# hi").unwrap();
        assert_eq!(
            pick_startup_file(dir.path()),
            Some(dir.path().join("README.md"))
        );

        std::fs::write(src.join("main.rs"), "fn main() {}").unwrap();
        assert_eq!(pick_startup_file(dir.path()), Some(src.join("main.rs")));
    }

    #[test]
    fn tab_helpers_label_cycle_and_reorder_within_project() {
        assert_eq!(tab_display_label(None, "agy", 0), "agy #1");
        assert_eq!(tab_display_label(Some("   "), "claude", 2), "claude #3");
        assert_eq!(
            tab_display_label(Some(" fix-paste "), "agy", 0),
            "fix-paste"
        );

        let vis = [10u64, 20, 30];
        assert_eq!(cycle_tab_id(&vis, 10, 1), Some(20));
        assert_eq!(cycle_tab_id(&vis, 30, 1), Some(10));
        assert_eq!(cycle_tab_id(&vis, 10, -1), Some(30));
        assert_eq!(cycle_tab_id(&[], 10, 1), None);

        let all = [(1u64, 100i64), (2, 200), (3, 100), (4, 100)];
        assert_eq!(reorder_tab_positions(&all, 100, 1, 4), Some((0, 3)));
        assert_eq!(reorder_tab_positions(&all, 100, 1, 2), None);
        assert_eq!(reorder_tab_positions(&all, 100, 1, 1), None);
    }

    #[test]
    fn active_terminal_filters_strictly_to_selected_project() {
        let sessions = [(1u64, 10i64), (2, 20), (3, 10)];
        // Keeps focused session when it belongs to the selected project.
        assert_eq!(
            active_terminal_for_project(sessions.into_iter(), Some(10), Some(1)),
            Some(1)
        );
        // Ignores focused session from another project and picks last matching.
        assert_eq!(
            active_terminal_for_project(sessions.into_iter(), Some(10), Some(2)),
            Some(3)
        );
        // Returns None when selected project has no open terminals.
        assert_eq!(
            active_terminal_for_project(sessions.into_iter(), Some(30), Some(2)),
            None
        );
        assert_eq!(
            active_terminal_for_project(sessions.into_iter(), None, Some(1)),
            None
        );
    }

    #[test]
    fn terminals_dock_right_stack_as_tabs_and_close_cleanly() {
        let mut tiles = Tiles::default();
        let preview = tiles.insert_pane(Pane::FilePreview);
        let mut tree = Tree::new("test_wb", preview, tiles);

        let t1 = tree.tiles.insert_pane(Pane::AiTerminal { session_id: 1 });
        attach_terminal_to_tree(&mut tree, t1);

        let root = tree.root.unwrap();
        match tree.tiles.get(root) {
            Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(lin))) => {
                assert_eq!(lin.dir, egui_tiles::LinearDir::Horizontal);
                assert_eq!(lin.children.len(), 2);
                assert_eq!(lin.children[0], preview);
            }
            other => panic!("expected horizontal split, got {other:?}"),
        }

        let t2 = tree.tiles.insert_pane(Pane::AiTerminal { session_id: 2 });
        attach_terminal_to_tree(&mut tree, t2);

        let tabs_id = match tree.tiles.get(root) {
            Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(lin))) => {
                lin.children[1]
            }
            other => panic!("expected horizontal split, got {other:?}"),
        };
        match tree.tiles.get(tabs_id) {
            Some(egui_tiles::Tile::Container(egui_tiles::Container::Tabs(tabs))) => {
                assert_eq!(tabs.children, vec![t1, t2]);
                assert_eq!(tabs.active, Some(t2));
            }
            other => panic!("expected Tabs container, got {other:?}"),
        }

        remove_terminal_tile(&mut tree, 1);
        assert!(tree.tiles.get(t1).is_none());
        assert!(tree.tiles.get(t2).is_some());

        remove_terminal_tile(&mut tree, 2);
        assert!(tree.tiles.get(t2).is_none());
        assert_eq!(tree.root, Some(preview));
    }

    #[test]
    fn drain_git_rx_updates_badges_and_clears_only_on_disconnect() {
        let mut badges = HashMap::new();
        let (tx, rx) = mpsc::channel();
        let mut slot = Some(rx);
        let b = GitBadge {
            branch: "main".into(),
            dirty_count: 2,
            modified_paths: HashSet::new(),
        };
        tx.send((1, Some(b.clone()))).unwrap();

        // Still connected: keeps slot occupied so periodic refresh will not overlap.
        assert!(!drain_git_rx(&mut slot, &mut badges));
        assert!(slot.is_some());
        assert_eq!(badges.get(&1), Some(&b));

        // Disconnected after removing badge: clears slot so next interval can run.
        tx.send((1, None)).unwrap();
        drop(tx);
        assert!(drain_git_rx(&mut slot, &mut badges));
        assert!(slot.is_none());
        assert!(!badges.contains_key(&1));
    }

    #[test]
    fn take_pending_terminals_drains_only_clicked_project_and_preserves_metadata() {
        let mut pending = vec![
            SavedTerminal {
                project_id: 1,
                agent_id: "agy".into(),
                is_focused: false,
                session_id: Some("s1".into()),
                title: Some("tab-1".into()),
            },
            SavedTerminal {
                project_id: 2,
                agent_id: "claude".into(),
                is_focused: true,
                session_id: Some("s2".into()),
                title: Some("tab-2".into()),
            },
            SavedTerminal {
                project_id: 1,
                agent_id: "codex".into(),
                is_focused: true,
                session_id: None,
                title: None,
            },
        ];

        let taken = take_pending_terminals_for_project(&mut pending, 1);
        assert_eq!(taken.len(), 2);
        assert_eq!(taken[0].session_id.as_deref(), Some("s1"));
        assert_eq!(taken[0].title.as_deref(), Some("tab-1"));
        assert!(taken[1].is_focused);

        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].project_id, 2);
        assert!(pending[0].is_focused);
        assert_eq!(pending[0].title.as_deref(), Some("tab-2"));
    }

    #[test]
    fn preview_dock_state_collapses_and_expands_with_hysteresis() {
        // Below 280px collapses.
        assert!(update_preview_dock_state(
            false,
            660.0,
            396.0,
            PREVIEW_COLLAPSE_W,
            PREVIEW_EXPAND_W
        ));
        // Inside hysteresis band (295px): stays undocked if undocked, stays docked if docked.
        assert!(!update_preview_dock_state(
            false,
            691.0,
            396.0,
            PREVIEW_COLLAPSE_W,
            PREVIEW_EXPAND_W
        ));
        assert!(update_preview_dock_state(
            true,
            691.0,
            396.0,
            PREVIEW_COLLAPSE_W,
            PREVIEW_EXPAND_W
        ));
        // At/above 310px expands back.
        assert!(!update_preview_dock_state(
            true,
            706.0,
            396.0,
            PREVIEW_COLLAPSE_W,
            PREVIEW_EXPAND_W
        ));
    }

    #[test]
    fn sync_resized_layout_tracks_changes_and_preserves_hidden_terminal_width() {
        let mut settings = AppSettings::default();
        assert!(!sync_resized_layout(
            &mut settings,
            Some(SIDEBAR_DEFAULT_W),
            Some(TERMINAL_DEFAULT_W),
            Some((WINDOW_DEFAULT_W, WINDOW_DEFAULT_H)),
        ));
        assert_eq!(settings.sidebar_width, None);
        assert_eq!(settings.terminal_width, None);
        assert_eq!(settings.window_width, None);
        assert_eq!(settings.window_height, None);

        assert!(sync_resized_layout(
            &mut settings,
            Some(300.0),
            Some(480.0),
            Some((1440.0, 900.0)),
        ));
        assert_eq!(settings.sidebar_width, Some(300.0));
        assert_eq!(settings.terminal_width, Some(480.0));
        assert_eq!(settings.window_width, Some(1440.0));
        assert_eq!(settings.window_height, Some(900.0));

        // Sub-pixel jitter must not mark dirty.
        assert!(!sync_resized_layout(
            &mut settings,
            Some(300.3),
            Some(480.2),
            Some((1440.4, 899.7)),
        ));

        // Hidden/docked terminal must preserve saved terminal_width.
        assert!(sync_resized_layout(
            &mut settings,
            Some(320.0),
            None,
            Some((1440.0, 900.0)),
        ));
        assert_eq!(settings.sidebar_width, Some(320.0));
        assert_eq!(settings.terminal_width, Some(480.0));
    }
}
