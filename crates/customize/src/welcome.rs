//! The welcome guide (UI/WelcomeView.swift): four steps beside a large live preview. Shown on a
//! first launch, and from the tray's Welcome Guide item. The desktop stays as it was until the
//! last step's Set as Wallpaper, so nothing changes under someone who only opened the app to
//! look. Opened again later, with the scene already on the desktop, its changes show there as
//! they're made, and it says so.
//!
//! It's a mode of the Customize window rather than a window of its own, so the two share one
//! preview renderer and one copy of the settings: the window takes the guide's size and title,
//! and goes back to Customize after (or closes, when it was opened for the guide alone).

use deepfield::app_state::AppState;
use deepfield::config::WallpaperConfig;
use deepfield::tweaks::{self, Tweak};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::accesskit::Toggled;
use gpui_kit::component::{Disableable, Icon, IconName, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use deepfield::text::text;
use deepfield::tr;

use crate::app::Settings;
use crate::controls::{focus_ring, readable, tab_stop, WithWindow};
use crate::platform;
use crate::theme;

pub const PREVIEW_BOX: (f32, f32) = (800.0, 500.0);
const PANEL_W: f32 = 330.0;
const PAD: f32 = 24.0;
pub const WINDOW: (f32, f32) = (PREVIEW_BOX.0 + 2.0 * PAD + 1.0 + PANEL_W + 2.0 * PAD, 640.0);
/// Two columns of thumbnails across the panel.
pub const GALLERY_BOX: ((f32, f32), usize) = ((158.0, 99.0), 2);
pub const STEPS: usize = 4;

pub struct Guide {
    pub step: usize,
    /// the settings as the guide opened, which the tweaks undo to
    base: WallpaperConfig,
    /// the scene was already on the desktop as the guide opened
    on_desktop: bool,
    launch_at_login: bool,
    /// The lock screen choice, if one was made. It replaces the lock screen picture, so it waits
    /// for the last step's button.
    lock_screen_choice: Option<bool>,
    /// The window opened for the guide alone, so finishing closes it; otherwise it goes back to
    /// Customize at the size it had.
    alone: bool,
    customize_size: Size<Pixels>,
}

/// Symbols from the platform's symbol font standing in for the Mac's SF Symbols.
fn symbol(id: &str) -> &'static str {
    match id {
        "chunky" => "\u{25a6}",
        "smooth" => "\u{25cd}",
        "retro" => "\u{25a9}",
        "glow" => "\u{2726}",
        "vivid" => "\u{25d5}",
        "moody" => "\u{25d0}",
        _ => "\u{2605}",
    }
}

impl Settings {
    /// Opens the guide at its first step (WelcomeWindowController.show).
    pub fn open_guide(&mut self, alone: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.guide.is_none() {
            self.flush();
            let on_desktop = AppState::load().wallpaper_enabled && platform::wallpaper_running();
            self.guide = Some(Guide {
                step: 0,
                base: self.store.config.clone(),
                on_desktop,
                launch_at_login: self.login_item,
                lock_screen_choice: None,
                alone,
                customize_size: window.bounds().size,
            });
            window.set_window_title(platform::WELCOME_TITLE);
            if !alone {
                window.resize(size(px(WINDOW.0), px(WINDOW.1)));
            }
            self.thumbs_due = Some(std::time::Instant::now());
        }
        window.activate_window();
        cx.notify();
    }

    fn guide_move(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(g) = &mut self.guide {
            g.step = (g.step as isize + by).clamp(0, STEPS as isize - 1) as usize;
        }
        cx.notify();
    }

    fn guide_done(&mut self, set_wallpaper: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.guide.take() else { return };
        if set_wallpaper {
            if g.launch_at_login != self.login_item {
                if let Err(e) = platform::set_login_item(g.launch_at_login) {
                    self.flash(tr!("welcome-login-failed", error = &e.to_string()));
                }
                self.login_item = platform::login_item().is_some();
            }
            if let Some(on) = g.lock_screen_choice {
                self.edit(cx, |c| c.lock_screen_still = on);
            }
        }
        // saved before a wallpaper starts, which then reads it; the window is frozen meanwhile,
        // so no longer than closing waits
        self.save_now(std::time::Instant::now() + crate::app::CLOSE_WAIT);
        // Seen only now, before a wallpaper starts and looks: a guide closed with the X, or one
        // that never opened, comes back at the next start (`AppState::guide_due`).
        AppState::update(|s| s.welcome_shown = true);
        // Done leaves Show on Desktop as it is, in case it was switched off meanwhile
        if set_wallpaper && !g.on_desktop {
            match self.set_on_desktop(true) {
                Ok(()) => {}
                // the window and the process are about to end: shown before they do
                Err(e) if g.alone => platform::error_box(&e),
                // at the end of this effect cycle, still inside GPUI's update: the ticks that
                // run under the box fail and are skipped, and the tick carries on after it
                Err(e) => cx.defer(move |_| platform::error_box(&e)),
            }
        }
        if g.alone {
            window.remove_window();
            return;
        }
        window.set_window_title(platform::WINDOW_TITLE);
        window.resize(g.customize_size);
        self.thumbs_due = Some(std::time::Instant::now());
        cx.notify();
    }

    pub fn render_guide(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(g) = &self.guide else { return div().into_any_element() };
        let step = g.step;
        let fitted = self.preview_fitted(window);
        let title = self.store.config.scene.title();
        let preview = div()
            .id("guide-preview")
            .role(Role::Image)
            .aria_label(tr!("customize-preview-label", scene = title))
            .w(px(fitted.0))
            .h(px(fitted.1))
            .bg(gpui_kit::black())
            .rounded(px(6.0))
            .border_1()
            .border_color(theme::white(0.14))
            .overflow_hidden()
            .child(self.slot.element(fitted.0 - 2.0, fitted.1 - 2.0, 5.0))
            .when_some(self.preview_error.clone(), |d, e| {
                d.child(div().p_4().text_color(theme::secondary()).child(readable(tr!("customize-preview-failed", error = &e.to_string()))))
            });
        let stage = div()
            .w(px(PREVIEW_BOX.0 + 2.0 * PAD))
            .h_full()
            .flex_none()
            .p(px(PAD))
            .bg(theme::stage_bg())
            // the preview and its caption sit in the middle of the column, however short a wide
            // screen makes the preview
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(10.0))
            .child(div().w(px(PREVIEW_BOX.0)).flex().justify_center().child(preview))
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(theme::secondary())
                    .child(readable(tr!("welcome-preview-caption", scene = title))),
            );

        let body = match step {
            0 => self.guide_hello(),
            1 => self.guide_scene(cx),
            2 => self.guide_tweaks(cx),
            _ => self.guide_finish(cx),
        };
        let panel = div()
            .flex_1()
            .h_full()
            .min_w(px(0.0))
            .px(px(PAD))
            .pt(px(PAD))
            .bg(theme::inspector_bg())
            .border_l_1()
            .border_color(theme::white(0.08))
            .flex()
            .flex_col()
            .child(step_dots(step).mb(px(18.0)))
            .child(div().flex_1().min_h(px(0.0)).overflow_hidden().flex().flex_col().child(body))
            .child(self.guide_navigation(window, cx));
        div().size_full().flex().flex_row().child(stage).child(panel).into_any_element()
    }

    fn guide_hello(&self) -> AnyElement {
        let on_desktop = self.guide.as_ref().is_some_and(|g| g.on_desktop);
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(heading("guide-welcome", text("welcome-title")).text_size(px(24.0)))
            .child(readable(text("welcome-intro")))
            .child(div().text_color(theme::secondary()).child(readable(text(if on_desktop {
                "welcome-intro-on-desktop"
            } else {
                "welcome-intro-not-on-desktop"
            }))))
            .child(
                div()
                    .pt(px(4.0))
                    .text_color(theme::secondary())
                    .child(readable(text("welcome-afterwards"))),
            )
            .into_any_element()
    }

    fn guide_scene(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let blurb = self.store.config.scene.blurb();
        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(heading("guide-pick", text("welcome-pick")))
            .child(div().min_h(px(36.0)).text_size(px(12.0)).text_color(theme::secondary()).child(readable(blurb)))
            .child(
                div()
                    .id("guide-gallery")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(self.render_gallery(GALLERY_BOX.1, cx)),
            )
            .into_any_element()
    }

    fn guide_tweaks(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let c = self.store.config.clone();
        let Some(base) = self.guide.as_ref().map(|g| g.base.clone()) else { return div().into_any_element() };
        let rows: Vec<_> = tweaks::offered(c.scene).into_iter().map(|t| self.tweak_row(t, (t.is_on)(&c), cx)).collect();
        let undone = tweaks::undoing_all(&c, &base);
        let can_undo = undone != c;
        let undo = Button::new("undo-all")
            .label(text("welcome-undo-all"))
            .small()
            .disabled(!can_undo)
            .on_click(cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| {
                let undone = undone.clone();
                this.edit(cx, |c| *c = undone);
            }));
        div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(heading("guide-looks", text("welcome-looks")))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme::secondary())
                    .child(readable(text("welcome-looks-note"))),
            )
            .child(
                div()
                    .id("guide-tweaks")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(div().py(px(2.0)).flex().flex_col().gap(px(8.0)).children(rows)),
            )
            .child(div().flex().child(undo))
            .into_any_element()
    }

    fn tweak_row(&mut self, t: &'static Tweak, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let tint = if on { theme::accent() } else { theme::secondary() };
        let mark = if on {
            Icon::new(IconName::CircleCheck).text_color(theme::accent()).into_any_element()
        } else {
            div().size(px(14.0)).rounded_full().border_1().border_color(theme::secondary()).into_any_element()
        };
        let toggle = cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| {
            let Some(base) = this.guide.as_ref().map(|g| g.base.clone()) else { return };
            this.edit(cx, |c| t.toggle(c, &base));
        });
        // a check box to a screen reader, named and described as it shows (the Mac marks the
        // button selected); the symbol and the circle are decoration. A Tab stop that Space and
        // Enter toggle, as GPUI clicks a focused element on those keys.
        WithWindow::new(move |window, cx| {
            let handle = tab_stop(format!("tweak-{}", t.id), window, cx);
            let row = div()
                .id(SharedString::from(format!("tweak-{}", t.id)))
                .role(Role::CheckBox)
                .aria_label(t.title())
                .aria_description(t.detail())
                .aria_toggled(if on { Toggled::True } else { Toggled::False })
                .track_focus(&handle)
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(9.0))
                .rounded(px(8.0))
                .cursor_pointer()
                .bg(theme::white(if on { 0.1 } else { 0.03 }))
                .hover(|s| s.bg(theme::white(if on { 0.1 } else { 0.06 })))
                .border_1()
                .border_color(if on { theme::accent().opacity(0.7) } else { theme::white(0.08) })
                .child(
                    div()
                        .w(px(28.0))
                        .flex()
                        .justify_center()
                        .font_family(platform::fonts().symbols)
                        .text_size(px(18.0))
                        .text_color(tint)
                        .child(symbol(t.id)),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(div().font_weight(FontWeight::MEDIUM).child(t.title()))
                        .child(div().text_size(px(11.0)).text_color(theme::secondary()).child(t.detail())),
                )
                .child(mark)
                .on_click(toggle);
            // inside the row's edge, since the list's scroll view clips at its sides
            focus_ring(row, &handle, 8.0, 1.0, -2.0, window).into_any_element()
        })
        .into_any_element()
    }

    fn guide_finish(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(g) = &self.guide else { return div().into_any_element() };
        let title = self.store.config.scene.title();
        let lock = g.lock_screen_choice.unwrap_or(self.store.config.lock_screen_still);
        let body = if g.on_desktop {
            tr!("welcome-ready-on-desktop", scene = title)
        } else {
            tr!("welcome-ready-not-on-desktop", scene = title)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(heading("guide-ready", text("welcome-ready")))
            .child(readable(body))
            .child(Checkbox::new("guide-login").label(text("welcome-login")).checked(g.launch_at_login).on_click(
                cx.listener(|this: &mut Settings, on: &bool, _, cx| {
                    if let Some(g) = &mut this.guide {
                        g.launch_at_login = *on;
                    }
                    cx.notify();
                }),
            ))
            .child(Checkbox::new("guide-lock").label(text("welcome-lock-screen")).checked(lock).on_click(
                cx.listener(|this: &mut Settings, on: &bool, _, cx| {
                    if let Some(g) = &mut this.guide {
                        g.lock_screen_choice = Some(*on);
                    }
                    cx.notify();
                }),
            ))
            .child(
                div()
                    .text_size(px(12.0))
                    .text_color(theme::secondary())
                    .child(readable(text("welcome-lock-screen.help"))),
            )
            .into_any_element()
    }

    fn guide_navigation(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(g) = &self.guide else { return div().into_any_element() };
        let (step, on_desktop) = (g.step, g.on_desktop);
        let last = step == STEPS - 1;
        let left = if last && !on_desktop {
            Some(
                Button::new("guide-not-now")
                    .label(text("welcome-not-now"))
                    .tooltip(text("welcome-not-now.help"))
                    .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, window, cx| this.guide_done(false, window, cx))),
            )
        } else if step > 0 {
            Some(
                Button::new("guide-back")
                    .label(text("welcome-back"))
                    .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, _, cx| this.guide_move(-1, cx))),
            )
        } else {
            None
        };
        let right = if last {
            Button::new("guide-done")
                .label(text(if on_desktop { "welcome-done" } else { "customize-set-as-wallpaper" }))
                .primary()
                .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, window, cx| this.guide_done(true, window, cx)))
        } else {
            Button::new("guide-next")
                .label(text(if step == 0 { "welcome-get-started" } else { "welcome-continue" }))
                .primary()
                .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, _, cx| this.guide_move(1, cx)))
        };
        div()
            .pt(px(16.0))
            .pb(px(PAD))
            // Opaque and down to the window's edge: a gallery row scrolled wholly out of view can
            // still leak a line of pixels below its clip, which this covers.
            .bg(theme::inspector_bg())
            .flex()
            .items_center()
            .justify_between()
            .child(div().when_some(left, |d, b| d.child(b)))
            .child(right)
            .into_any_element()
    }
}

fn heading(id: &'static str, text: &'static str) -> Stateful<Div> {
    crate::controls::heading(id, text, 1).text_size(px(20.0)).font_weight(FontWeight::SEMIBOLD)
}

/// One dot per step, the current one drawn long; read as "Step 2 of 4" (WelcomeView.swift).
fn step_dots(step: usize) -> Stateful<Div> {
    div()
        .id("guide-step")
        .role(Role::Label)
        .aria_value(tr!("welcome-step", step = (step + 1) as i64, steps = STEPS as i64))
        .flex()
        .gap(px(6.0))
        .children((0..STEPS).map(|s| {
        div()
            .h(px(6.0))
            .w(px(if s == step { 18.0 } else { 6.0 }))
            .rounded_full()
            .bg(if s == step { theme::accent() } else { theme::white(0.2) })
    }))
}
