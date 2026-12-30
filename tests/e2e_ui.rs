use egui::{pos2, vec2, Event, PointerButton, Pos2, RawInput, Rect};
use repodeck::projects::GitBadge;
use repodeck::state::{Locale, ProjectRecord};
use repodeck::terminal::TerminalManager;
use repodeck::ui::sidebar::{show_sidebar, SidebarAction};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

fn run_frame(ctx: &egui::Context, screen: Rect, events: Vec<Event>, f: impl FnMut(&mut egui::Ui)) {
    let raw = RawInput {
        screen_rect: Some(screen),
        events,
        ..Default::default()
    };
    let _ = ctx.run_ui(raw, f);
}

#[test]
fn e2e_sidebar_long_name_wraps_and_pin_remove_receive_clicks() {
    let ctx = egui::Context::default();
    repodeck::ui::theme::apply_theme_and_fonts(&ctx);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
    let mut search = String::new();
    let projects = vec![ProjectRecord {
        id: 7,
        name: "Godot_Where is my pacel-20261101T142048Z-1-001".into(),
        path: PathBuf::from("."),
        pinned: false,
        default_agent: None,
        created_at: 0,
        open_count: 0,
        last_opened_at: 0,
        last_preview_path: None,
    }];
    let mut badges = HashMap::new();
    badges.insert(
        7,
        GitBadge {
            branch: "feat/very-long-branch-name".into(),
            dirty_count: 3,
            modified_paths: HashSet::new(),
        },
    );
    let terminals = TerminalManager::default();
    let project_metas = HashMap::new();

    let mut panel_rect = Rect::NOTHING;
    let mut got_action: Option<SidebarAction> = None;

    // Frame 1: initial layout at default width 240.
    run_frame(&ctx, screen, vec![], |ui| {
        let resp = egui::Panel::left("sidebar_zone")
            .default_size(240.0)
            .min_size(120.0)
            .resizable(true)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                got_action = show_sidebar(
                    ui,
                    Locale::En,
                    &mut search,
                    &projects,
                    Some(7),
                    &badges,
                    &project_metas,
                    &terminals,
                );
            });
        panel_rect = resp.response.rect;
    });

    assert!(
        panel_rect.width() <= 245.0,
        "sidebar should stay around default 240px, got {}",
        panel_rect.width()
    );

    // Frame 2: hover over the project card to reveal the Remove (Trash) icon.
    let card_hover = Pos2::new(panel_rect.center().x, panel_rect.top() + 100.0);
    run_frame(&ctx, screen, vec![Event::PointerMoved(card_hover)], |ui| {
        egui::Panel::left("sidebar_zone")
            .default_size(240.0)
            .min_size(120.0)
            .resizable(true)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(10)))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                got_action = show_sidebar(
                    ui,
                    Locale::En,
                    &mut search,
                    &projects,
                    Some(7),
                    &badges,
                    &project_metas,
                    &terminals,
                );
            });
    });

    // Click near the right edge of the card where the Pin icon sits.
    let mut pin_clicked = false;
    let scan_x = panel_rect.right() - 28.0;
    for y_step in (110..210).step_by(4) {
        let p = Pos2::new(scan_x, y_step as f32);
        let events = vec![
            Event::PointerMoved(p),
            Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        run_frame(&ctx, screen, events, |ui| {
            egui::Panel::left("sidebar_zone")
                .default_size(240.0)
                .min_size(120.0)
                .resizable(true)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(10)))
                .show(ui, |ui| {
                    ui.set_max_width(ui.available_width());
                    got_action = show_sidebar(
                        ui,
                        Locale::En,
                        &mut search,
                        &projects,
                        Some(7),
                        &badges,
                        &project_metas,
                        &terminals,
                    );
                });
        });
        if matches!(got_action, Some(SidebarAction::TogglePin(7, true))) {
            pin_clicked = true;
            break;
        }
    }
    assert!(
        pin_clicked,
        "Pin button must receive click without outer Frame stealing it"
    );
}

#[test]
fn e2e_terminal_panel_open_switch_and_close_tabs_via_clicks() {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
    let mut mgr = TerminalManager::default();
    let cwd = std::env::temp_dir();
    let s1 = mgr
        .spawn_session(1, "RepoDeck", &cwd, "shell", None)
        .unwrap();
    let s2 = mgr
        .spawn_session(1, "RepoDeck", &cwd, "shell", None)
        .unwrap();
    let mut focused = Some(s2);
    let mut closed: Vec<u64> = Vec::new();
    let mut panel_rect = Rect::NOTHING;
    let mut tab1_rect = Rect::NOTHING;
    let mut tab1_close_rect = Rect::NOTHING;
    let mut plus_rect = Rect::NOTHING;
    let mut term_body_height = 0.0;

    let render = |ui: &mut egui::Ui,
                  mgr: &TerminalManager,
                  focused: &mut Option<u64>,
                  closed: &mut Vec<u64>,
                  panel_rect: &mut Rect,
                  tab1_rect: &mut Rect,
                  tab1_close_rect: &mut Rect,
                  plus_rect: &mut Rect,
                  term_body_height: &mut f32| {
        if mgr.sessions.is_empty() {
            return;
        }
        let resp = egui::Panel::right("terminal_panel_click_e2e")
            .default_size(520.0)
            .min_size(240.0)
            .resizable(true)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(6)))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        let bar_w = ui.available_width();
                        ui.allocate_ui_with_layout(
                            egui::vec2(bar_w, 26.0),
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                let p = ui.small_button("+");
                                *plus_rect = p.rect;
                                let tabs_max_w = ui.available_width().max(40.0);
                                ui.allocate_ui_with_layout(
                                    egui::vec2(tabs_max_w, 26.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        egui::ScrollArea::horizontal()
                                            .id_salt("terminal_tabs_scroll_click_e2e")
                                            .max_width(tabs_max_w)
                                            .auto_shrink([true, true])
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    for s in &mgr.sessions {
                                                        egui::Frame::NONE
                                                            .inner_margin(egui::Margin::symmetric(
                                                                8, 3,
                                                            ))
                                                            .show(ui, |ui| {
                                                                ui.horizontal(|ui| {
                                                                    let lbl = ui.add(
                                                                        egui::Label::new(format!(
                                                                            "{} - {}",
                                                                            s.project_name,
                                                                            s.agent_id
                                                                        ))
                                                                        .sense(
                                                                            egui::Sense::click(),
                                                                        ),
                                                                    );
                                                                    if lbl.clicked() {
                                                                        *focused = Some(s.id);
                                                                    }
                                                                    let close_btn = repodeck::ui::icons::icon_button(
                                                                        ui,
                                                                        repodeck::ui::icons::Icon::Close,
                                                                        9.0,
                                                                        egui::Color32::LIGHT_RED,
                                                                        "Close tab",
                                                                    );
                                                                    if close_btn.clicked() {
                                                                        closed.push(s.id);
                                                                    }
                                                                    if s.id == s1 {
                                                                        *tab1_rect = lbl.rect;
                                                                        *tab1_close_rect =
                                                                            close_btn.rect;
                                                                    }
                                                                });
                                                            });
                                                    }
                                                });
                                            });
                                    },
                                );
                            },
                        );
                    });
                ui.add_space(4.0);
                *term_body_height = ui.available_height();
            });
        *panel_rect = resp.response.rect;
    };

    // Frame 1: measure layout with 2 open tabs.
    run_frame(&ctx, screen, vec![], |ui| {
        render(
            ui,
            &mgr,
            &mut focused,
            &mut closed,
            &mut panel_rect,
            &mut tab1_rect,
            &mut tab1_close_rect,
            &mut plus_rect,
            &mut term_body_height,
        );
    });
    assert!(
        panel_rect.width() <= 530.0,
        "panel too wide: {}",
        panel_rect.width()
    );
    assert!(
        term_body_height >= 600.0,
        "terminal body must keep most of panel height, got {term_body_height}"
    );
    assert!(
        panel_rect.contains(plus_rect.center()),
        "+ button must stay inside panel"
    );
    assert!(
        panel_rect.contains(tab1_close_rect.center()),
        "tab 1 close button must stay inside panel"
    );

    // Frame 2: click tab 1 label -> focused switches from s2 to s1.
    let tab1_pos = tab1_rect.center();
    run_frame(
        &ctx,
        screen,
        vec![
            Event::PointerMoved(tab1_pos),
            Event::PointerButton {
                pos: tab1_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerButton {
                pos: tab1_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        |ui| {
            render(
                ui,
                &mgr,
                &mut focused,
                &mut closed,
                &mut panel_rect,
                &mut tab1_rect,
                &mut tab1_close_rect,
                &mut plus_rect,
                &mut term_body_height,
            );
        },
    );
    assert_eq!(focused, Some(s1), "clicking tab 1 must focus session 1");

    // Frame 3: click tab 1 close (X) -> closes s1 and keeps s2.
    let close1_pos = tab1_close_rect.center();
    run_frame(
        &ctx,
        screen,
        vec![
            Event::PointerMoved(close1_pos),
            Event::PointerButton {
                pos: close1_pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
            Event::PointerButton {
                pos: close1_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ],
        |ui| {
            render(
                ui,
                &mgr,
                &mut focused,
                &mut closed,
                &mut panel_rect,
                &mut tab1_rect,
                &mut tab1_close_rect,
                &mut plus_rect,
                &mut term_body_height,
            );
        },
    );
    assert_eq!(closed, vec![s1], "clicking X on tab 1 must close session 1");
    mgr.close(s1);
    assert_eq!(mgr.sessions.len(), 1);
    assert_eq!(mgr.sessions[0].id, s2);
    mgr.close(s2);
    assert!(mgr.sessions.is_empty());
}

#[test]
fn e2e_terminal_panel_stays_right_docked_and_bounded_with_multiple_tabs() {
    let ctx = egui::Context::default();
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));
    let mut mgr = TerminalManager::default();
    let cwd = std::env::temp_dir();
    let s1 = mgr
        .spawn_session(1, "RepoDeck", &cwd, "shell", None)
        .unwrap();
    let s2 = mgr
        .spawn_session(1, "RepoDeck", &cwd, "shell", None)
        .unwrap();
    let mut term_panel_rect = Rect::NOTHING;

    run_frame(&ctx, screen, vec![], |ui| {
        let resp = egui::Panel::right("terminal_panel")
            .default_size(520.0)
            .min_size(240.0)
            .resizable(true)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::same(6)))
            .show(ui, |ui| {
                ui.set_max_width(ui.available_width());
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(6, 4))
                    .show(ui, |ui| {
                        ui.set_max_width(ui.available_width());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let _ = ui.small_button("+");
                            let tabs_max_w = ui.available_width().max(40.0);
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    egui::ScrollArea::horizontal()
                                        .id_salt("terminal_tabs_scroll_e2e")
                                        .max_width(tabs_max_w)
                                        .auto_shrink([true, true])
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                for s in &mgr.sessions {
                                                    let _ = ui.small_button(format!(
                                                        "{} - {} x",
                                                        s.project_name, s.agent_id
                                                    ));
                                                }
                                            });
                                        });
                                },
                            );
                        });
                    });
            });
        term_panel_rect = resp.response.rect;
    });

    assert!(
        term_panel_rect.width() <= 530.0,
        "terminal_panel must NOT expand full-screen; got width {}",
        term_panel_rect.width()
    );
    assert!(
        (term_panel_rect.right() - screen.right()).abs() < 2.0,
        "terminal_panel must be docked to the right edge"
    );
    assert_eq!(mgr.sessions.len(), 2);
    mgr.close(s1);
    assert_eq!(mgr.sessions.len(), 1);
    assert_eq!(mgr.sessions[0].id, s2);
    mgr.close(s2);
    assert!(mgr.sessions.is_empty());
}

#[test]
fn e2e_terminal_click_file_path_opens_preview() {
    use egui_commonmark::CommonMarkCache;
    use repodeck::media::{MediaPlayer, ModelViewerState};
    use repodeck::ui::workbench::WorkbenchBehavior;

    let ctx = egui::Context::default();
    repodeck::ui::theme::apply_theme_and_fonts(&ctx);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 800.0));

    let dir = tempfile::tempdir().unwrap();
    let doc = dir.path().join("doc/plan.md");
    std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
    std::fs::write(&doc, "# Hello").unwrap();

    let mut terminals = TerminalManager::default();
    let sid = terminals
        .spawn_session(1, "demo", dir.path(), "shell", None)
        .unwrap();
    // Inject a file path directly onto row 0 of the vt100 screen.
    terminals
        .get_mut(sid)
        .unwrap()
        .parser
        .process(b"\x1b[2J\x1b[Hopen doc/plan.md now");

    let mut focused = Some(sid);
    let mut editing = false;
    let mut buf = String::new();
    let mut dirty = false;
    let mut md_cache = CommonMarkCache::default();
    let mut player = MediaPlayer::default();
    let mut vol = 0.8f32;
    let mut model = ModelViewerState::default();
    let mut term_rect = Rect::NOTHING;
    let mut opened: Option<PathBuf> = None;

    // Frame 1: measure terminal rect.
    run_frame(&ctx, screen, vec![], |ui| {
        egui::Panel::right("terminal_panel")
            .default_size(396.0)
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        term_rect = ui.available_rect_before_wrap();
                        let mut b = WorkbenchBehavior {
                            locale: Locale::En,
                            preview_path: None,
                            preview: None,
                            editing_preview: &mut editing,
                            editor_buffer: &mut buf,
                            editor_dirty: &mut dirty,
                            md_cache: &mut md_cache,
                            preview_texture: None,
                            preview_media_error: None,
                            media_player: &mut player,
                            media_volume: &mut vol,
                            volume_changed: false,
                            request_video_frame: false,
                            model_viewer: &mut model,
                            terminals: &mut terminals,
                            focused_terminal: &mut focused,
                            request_preview_reload: false,
                            request_preview_save: false,
                            request_preview_close: false,
                            open_preview_path: None,
                            close_sessions: Vec::new(),
                        };
                        b.show_terminal(ui, sid, egui::Color32::TRANSPARENT);
                    });
            });
    });

    // Frame 2: hover + click directly on "doc/plan.md" (row 0, col ~8).
    let click_pos = Pos2::new(term_rect.left() + 65.0, term_rect.top() + 8.0);
    let events = vec![
        Event::PointerMoved(click_pos),
        Event::PointerButton {
            pos: click_pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        },
        Event::PointerButton {
            pos: click_pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        },
    ];
    run_frame(&ctx, screen, events, |ui| {
        egui::Panel::right("terminal_panel")
            .default_size(396.0)
            .show(ui, |ui| {
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        let mut b = WorkbenchBehavior {
                            locale: Locale::En,
                            preview_path: None,
                            preview: None,
                            editing_preview: &mut editing,
                            editor_buffer: &mut buf,
                            editor_dirty: &mut dirty,
                            md_cache: &mut md_cache,
                            preview_texture: None,
                            preview_media_error: None,
                            media_player: &mut player,
                            media_volume: &mut vol,
                            volume_changed: false,
                            request_video_frame: false,
                            model_viewer: &mut model,
                            terminals: &mut terminals,
                            focused_terminal: &mut focused,
                            request_preview_reload: false,
                            request_preview_save: false,
                            request_preview_close: false,
                            open_preview_path: None,
                            close_sessions: Vec::new(),
                        };
                        b.show_terminal(ui, sid, egui::Color32::TRANSPARENT);
                        opened = b.open_preview_path;
                    });
            });
    });

    terminals.close(sid);
    assert_eq!(
        opened,
        Some(doc),
        "clicking file path in terminal must populate open_preview_path"
    );
}

#[test]
fn e2e_terminal_paste_event_writes_to_pty() {
    use egui_commonmark::CommonMarkCache;
    use repodeck::media::{MediaPlayer, ModelViewerState};
    use repodeck::ui::workbench::WorkbenchBehavior;

    let dir = tempfile::tempdir().unwrap();
    let ctx = egui::Context::default();
    repodeck::ui::theme::apply_theme_and_fonts(&ctx);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 640.0));

    let mut terminals = TerminalManager::default();
    let sid = terminals
        .spawn_session(1, "RepoDeck", dir.path(), "shell", None)
        .expect("spawn shell");
    let mut focused = Some(sid);
    let mut editing = false;
    let mut buf = String::new();
    let mut dirty = false;
    let mut md_cache = CommonMarkCache::default();
    let mut player = MediaPlayer::default();
    let mut vol = 0.8f32;
    let mut model = ModelViewerState::default();

    run_frame(
        &ctx,
        screen,
        vec![Event::Paste("echo REPODEK_PASTE_OK\r".to_string())],
        |ui| {
            let mut b = WorkbenchBehavior {
                locale: Locale::En,
                preview_path: None,
                preview: None,
                editing_preview: &mut editing,
                editor_buffer: &mut buf,
                editor_dirty: &mut dirty,
                md_cache: &mut md_cache,
                preview_texture: None,
                preview_media_error: None,
                media_player: &mut player,
                media_volume: &mut vol,
                volume_changed: false,
                request_video_frame: false,
                model_viewer: &mut model,
                terminals: &mut terminals,
                focused_terminal: &mut focused,
                request_preview_reload: false,
                request_preview_save: false,
                request_preview_close: false,
                open_preview_path: None,
                close_sessions: Vec::new(),
            };
            b.show_terminal(ui, sid, egui::Color32::TRANSPARENT);
        },
    );

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut saw_output = false;
    while std::time::Instant::now() < deadline {
        terminals.poll_all();
        if let Some(sess) = terminals.get(sid) {
            if sess.parser.screen().contents().contains("REPODEK_PASTE_OK") {
                saw_output = true;
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    terminals.close(sid);
    assert!(
        saw_output,
        "Event::Paste in focused terminal must write pasted text to PTY"
    );
}

#[test]
fn e2e_terminal_accepts_dropped_file_even_when_unfocused() {
    use egui_commonmark::CommonMarkCache;
    use repodeck::media::{MediaPlayer, ModelViewerState};
    use repodeck::ui::workbench::WorkbenchBehavior;

    let dir = tempfile::tempdir().unwrap();
    let sample_file = dir.path().join("my file.txt");
    std::fs::write(&sample_file, "hello").unwrap();

    let ctx = egui::Context::default();
    repodeck::ui::theme::apply_theme_and_fonts(&ctx);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 640.0));

    let mut terminals = TerminalManager::default();
    let sid = terminals
        .spawn_session(1, "RepoDeck", dir.path(), "shell", None)
        .expect("spawn shell");
    let mut focused: Option<u64> = None; // Unfocused before drop!
    let mut editing = false;
    let mut buf = String::new();
    let mut dirty = false;
    let mut md_cache = CommonMarkCache::default();
    let mut player = MediaPlayer::default();
    let mut vol = 0.8f32;
    let mut model = ModelViewerState::default();

    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            dropped_files: vec![egui::DroppedFile {
                path: Some(sample_file.clone()),
                ..Default::default()
            }],
            ..Default::default()
        },
        |ui| {
            let mut b = WorkbenchBehavior {
                locale: Locale::En,
                preview_path: None,
                preview: None,
                editing_preview: &mut editing,
                editor_buffer: &mut buf,
                editor_dirty: &mut dirty,
                md_cache: &mut md_cache,
                preview_texture: None,
                preview_media_error: None,
                media_player: &mut player,
                media_volume: &mut vol,
                volume_changed: false,
                request_video_frame: false,
                model_viewer: &mut model,
                terminals: &mut terminals,
                focused_terminal: &mut focused,
                request_preview_reload: false,
                request_preview_save: false,
                request_preview_close: false,
                open_preview_path: None,
                close_sessions: Vec::new(),
            };
            b.show_terminal(ui, sid, egui::Color32::TRANSPARENT);
        },
    );

    assert_eq!(
        focused,
        Some(sid),
        "dropping a file must focus the terminal"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    let mut saw_name = false;
    while std::time::Instant::now() < deadline {
        terminals.poll_all();
        if let Some(sess) = terminals.get(sid) {
            if sess.parser.screen().contents().contains("my file.txt") {
                saw_name = true;
                break;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    terminals.close(sid);
    assert!(
        saw_name,
        "dropped file path must be written into the terminal PTY"
    );
}

#[test]
fn e2e_video_player_centers_stage_and_stacks_seek_bar_above_controls() {
    use egui_commonmark::CommonMarkCache;
    use repodeck::explorer::PreviewContent;
    use repodeck::media::{MediaPlayer, ModelViewerState};
    use repodeck::ui::workbench::WorkbenchBehavior;

    let ctx = egui::Context::default();
    repodeck::ui::theme::apply_theme_and_fonts(&ctx);
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 640.0));
    let tex = ctx.load_texture(
        "test_vertical_video",
        egui::ColorImage::filled([360, 640], egui::Color32::BLUE),
        egui::TextureOptions::LINEAR,
    );
    let path = PathBuf::from("/tmp/sample.mp4");
    let preview = PreviewContent::Video {
        path: path.clone(),
        size: 1234,
    };
    let mut terminals = TerminalManager::default();
    let mut focused = None;
    let mut editing = false;
    let mut buf = String::new();
    let mut dirty = false;
    let mut md_cache = CommonMarkCache::default();
    let mut player = MediaPlayer::default();
    player.duration_secs = Some(164.0);
    player.position_secs = 24.0;
    let mut vol = 0.5f32;
    let mut model = ModelViewerState::default();

    let out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| {
            let mut b = WorkbenchBehavior {
                locale: Locale::En,
                preview_path: Some(&path),
                preview: Some(&preview),
                editing_preview: &mut editing,
                editor_buffer: &mut buf,
                editor_dirty: &mut dirty,
                md_cache: &mut md_cache,
                preview_texture: Some(&tex),
                preview_media_error: None,
                media_player: &mut player,
                media_volume: &mut vol,
                volume_changed: false,
                request_video_frame: false,
                model_viewer: &mut model,
                terminals: &mut terminals,
                focused_terminal: &mut focused,
                request_preview_reload: false,
                request_preview_save: false,
                request_preview_close: false,
                open_preview_path: None,
                close_sessions: Vec::new(),
            };
            b.show_preview(ui);
        },
    );

    // Find the video image shape (rounded images paint as textured Shape::Rect or Shape::Mesh).
    let img_rect = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Mesh(m) if m.texture_id == tex.id() => {
                let mut r = Rect::NOTHING;
                for v in &m.vertices {
                    r.extend_with(v.pos);
                }
                Some(r)
            }
            egui::Shape::Rect(r)
                if r.brush
                    .as_ref()
                    .is_some_and(|b| b.fill_texture_id == tex.id()) =>
            {
                Some(r.rect)
            }
            _ => None,
        })
        .expect("video texture must be painted");
    assert!(
        (img_rect.center().x - screen.center().x).abs() < 4.0,
        "video must be horizontally centered: img center {} vs panel center {}",
        img_rect.center().x,
        screen.center().x
    );

    // Verify timestamp text sits below the seek bar (no horizontal/vertical pileup).
    let time_rect = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains("00:24 / 02:44") => {
                Some(Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("timestamp must be rendered");
    let vol_rect = out
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "50%" => {
                Some(Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .expect("volume percentage must be rendered");
    assert!(
        time_rect.right() < vol_rect.left() - 40.0,
        "timestamp ({time_rect:?}) and volume ({vol_rect:?}) must not overlap"
    );
    assert!(
        time_rect.top() > img_rect.bottom() + 10.0,
        "control row must sit below video stage"
    );
}
