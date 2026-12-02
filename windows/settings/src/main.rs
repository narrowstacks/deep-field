//! Deep Field's Customize window for Windows, after the macOS app's (Sources/DeepField/UI).
//! It edits config.json in %APPDATA%\DeepField, which the running wallpaper re-reads within a
//! second, and previews the look with the deepfield library's renderer.
#![windows_subsystem = "windows"]

mod app;
mod controls;
mod model;
mod phone_tab;
mod presets_menu;
mod preview;
mod render;
mod schedule_tab;
mod platform;
mod supervise;
mod tabs;
mod theme;
mod welcome;


use gpui_kit::*;

fn main() {
    // first, so a panic anywhere (GPUI's platform setup, a window callback) reaches the log: this
    // windowed program has no stderr for Rust's own hook to print to
    deepfield::install_panic_hook();
    if !platform::claim_single_instance() {
        return;
    }
    deepfield::start_log("settings");
    // Opened for the welcome guide (the wallpaper's first launch, or the tray's Welcome Guide
    // while this wasn't running): the window starts at the guide's size, as the guide.
    let request = platform::customize_request_path();
    let welcome = std::env::args().any(|a| a == "--welcome")
        || std::fs::read_to_string(&request).is_ok_and(|r| r.trim() == "welcome");
    if welcome {
        let _ = std::fs::remove_file(&request);
    }
    // A panic that unwinds this far would otherwise end the program with the window never shown
    // or just gone. One inside a window procedure can't unwind out of it and aborts instead; the
    // hook has logged it by then.
    if let Err(payload) = std::panic::catch_unwind(move || run(welcome)) {
        let what = supervise::panic_message(payload.as_ref());
        deepfield::log::write_str(deepfield::log::Level::Error, "settings/main.rs",
            &format!("Customize stopped after an internal error: {what}"));
        let log = deepfield::log::path().map(|p| p.display().to_string());
        platform::error_box(&supervise::crash_text(&what, log.as_deref()));
        std::process::exit(1);
    }
}

fn run(welcome: bool) {
    gpui_kit::application().with_assets(gpui_kit::assets::Assets).run(move |cx| {
        gpui_kit::init(cx);
        theme::apply(cx);
        app::bind_keys(cx);
        let (w, h, title) = if welcome {
            (welcome::WINDOW.0, welcome::WINDOW.1, platform::WELCOME_TITLE)
        } else {
            (theme::WINDOW_W, theme::WINDOW_H, platform::WINDOW_TITLE)
        };
        let size = size(px(w), px(h));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size, cx))),
            titlebar: Some(TitlebarOptions { title: Some(title.into()), ..Default::default() }),
            window_min_size: Some(gpui_kit::size(px(theme::MIN_W), px(theme::MIN_H))),
            app_id: Some("DeepField.Settings".into()),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, |window, cx| {
            let settings = cx.new(|cx| {
                let mut s = app::Settings::new(window, cx);
                if welcome {
                    s.open_guide(true, window, cx);
                }
                s
            });
            cx.new(|cx| preview::Shell::new(settings, cx))
        });
        if let Err(e) = opened {
            platform::error_box(&format!("Could not open the settings window: {e}"));
            cx.quit();
            return;
        }
        platform::dark_title_bar();
        // closing the window ends the app; the view saves any pending change as it goes
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
    });
}
