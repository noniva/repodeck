use repodeck::ui::RepoDeckApp;

fn load_app_icon() -> Option<eframe::egui::IconData> {
    let img = image::load_from_memory_with_format(
        include_bytes!("../assets/app-icon.png"),
        image::ImageFormat::Png,
    )
    .ok()?
    .into_rgba8();
    let (width, height) = img.dimensions();
    Some(eframe::egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result {
    let (initial_w, initial_h) = repodeck::state::StateStore::open_default()
        .ok()
        .and_then(|s| s.get_settings().ok())
        .and_then(|s| s.window_width.zip(s.window_height))
        .unwrap_or((1280.0, 800.0));
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size([initial_w, initial_h])
        .with_min_inner_size([900.0, 600.0])
        .with_transparent(true)
        .with_title("RepoDeck");

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    #[cfg(target_os = "macos")]
    {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }
    #[cfg(not(target_os = "macos"))]
    {
        viewport = viewport.with_decorations(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "RepoDeck",
        options,
        Box::new(|cc| Ok(Box::new(RepoDeckApp::new(cc)))),
    )
}
