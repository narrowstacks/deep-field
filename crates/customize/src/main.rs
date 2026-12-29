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
    deepfield::use_system_proxy();
    let asked = std::env::args().any(|a| a == "--welcome");
    let request = platform::customize_request_path();
    // a .deepfield file opened from the file manager: the window shows it once it runs, whether
    // this start becomes the window or the one already open does
    let file = std::env::args_os().skip(1).map(std::path::PathBuf::from).find(|p| p.is_file());
    if let Some(file) = &file {
        // the settings folder may not be there yet, on the first start
        if let Some(dir) = request.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&request, format!("{}{}", app::OPEN_PRESET, file.display()));
    }
    if !platform::claim_single_instance() {
        // the running window, now brought forward, opens the guide when it next looks
        if asked {
            let _ = std::fs::write(&request, "welcome");
        }
        return;
    }
    deepfield::start_log("settings");
    // A request left by a start that failed would otherwise turn this later, plain launch into
    // the guide, closing when it ends.
    let written = std::fs::metadata(&request).and_then(|m| m.modified()).ok();
    if written.is_some_and(|t| !request_is_fresh(t, std::time::SystemTime::now())) {
        deepfield::log::write_str(deepfield::log::Level::Info, "settings/main.rs",
            "ignored a Customize request left by an earlier start");
        let _ = std::fs::remove_file(&request);
    }
    // Opened for the welcome guide (the wallpaper's first launch, or the tray's Welcome Guide
    // while this wasn't running): the window starts at the guide's size, as the guide.
    let welcome = asked || std::fs::read_to_string(&request).is_ok_and(|r| r.trim() == "welcome");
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
    platform::end_process()
}

/// How long a Customize request waits for this window to start: long enough for a slow cold
/// start (a virus scan of a new install), short enough that one left by a start that failed is
/// gone by the time someone tries again.
const REQUEST_FRESH: std::time::Duration = std::time::Duration::from_secs(15);

/// Whether a request written at `written` is still for this start. One dated in the future (the
/// clock set back meanwhile) counts as fresh.
fn request_is_fresh(written: std::time::SystemTime, now: std::time::SystemTime) -> bool {
    !matches!(now.duration_since(written), Ok(age) if age > REQUEST_FRESH)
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
        let opened = gpui_kit::open_window(options, cx, move |window, cx| {
            let settings = cx.new(|cx| {
                let mut s = app::Settings::new(window, cx);
                if welcome {
                    s.open_guide(true, window, cx);
                }
                s
            });
            cx.new(|cx| preview::Shell::new(settings, cx))
        });
        // the window opens asynchronously; the rest waits for it, since the title bar is styled
        // on the window it finds
        cx.spawn(async move |cx| {
            if let Err(e) = opened.await {
                platform::error_box(&deepfield::tr!("customize-open-failed", error = &e.to_string()));
                cx.update(|cx| cx.quit());
                return;
            }
            cx.update(|cx| {
                platform::dark_title_bar();
                // closing the window ends the app; the view saves any pending change as it goes
                cx.on_window_closed(|cx, _| cx.quit()).detach();
                cx.activate(true);
            });
        })
        .detach();
    });
}

#[cfg(test)]
mod tests {
    use super::{request_is_fresh, REQUEST_FRESH};
    use std::time::{Duration, SystemTime};

    #[test]
    fn a_request_left_by_an_earlier_start_is_ignored() {
        let now = SystemTime::now();
        assert!(request_is_fresh(now, now));
        assert!(request_is_fresh(now - Duration::from_secs(3), now), "just written by the wallpaper or the tray");
        assert!(request_is_fresh(now - REQUEST_FRESH, now));
        assert!(!request_is_fresh(now - REQUEST_FRESH - Duration::from_secs(1), now));
        assert!(!request_is_fresh(now - Duration::from_secs(3600), now), "left by a start that failed");
        assert!(request_is_fresh(now + Duration::from_secs(60), now), "the clock set back since");
    }
}
