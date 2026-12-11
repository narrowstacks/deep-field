//! The Phone section (UI/PhoneTab.swift and Mobile/PhoneExporter.swift): a portrait
//! recomposition of the current scene as a phone wallpaper, previewed on the stage in place of
//! the landscape preview. The still saves as a PNG and the loop as an MP4; the Mac's Live Photo
//! (and Add to Photos) needs Apple's frameworks, so the loop stands in for its movie.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use deepfield::mobile_export::{self, MobileOptions, Plan, PHONES, PIXEL_SIZES};
use deepfield::sliders;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable, Sizable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use deepfield::text::text;
use deepfield::tr;

use crate::app::Settings;
use crate::controls::{menu_name, readable, row, segmented, Group};
use crate::render::Job;
use crate::theme;

/// The largest the phone preview gets on the stage, as on the Mac.
const BOX: (f32, f32) = (394.0, 676.0);
const CAPTION_H: f32 = 30.0;
pub const GALLERY_SPACING: f32 = 20.0;

pub struct PhoneState {
    pub options: MobileOptions,
    /// an entry of `PHONES`, or None for a custom size
    pub model: Option<usize>,
    pub show_clock: bool,
    pub preview: Option<Arc<RenderImage>>,
    /// what the last preview request was for, so a change sends a new one
    pub sent: Option<(Plan, (u32, u32))>,
    pub generation: u64,
    pub busy: bool,
    pub progress: Option<f64>,
    pub status: String,
    /// the custom size's width and height fields, made when first shown
    size_inputs: Option<(Entity<InputState>, Entity<InputState>)>,
}

impl Default for PhoneState {
    fn default() -> PhoneState {
        PhoneState {
            options: MobileOptions::default(),
            model: Some(0),
            show_clock: true,
            preview: None,
            sent: None,
            generation: 0,
            busy: false,
            progress: None,
            status: String::new(),
            size_inputs: None,
        }
    }
}

impl Settings {
    pub fn phone_plan(&self) -> Plan {
        mobile_export::plan(self.config(), &self.phone.options)
    }

    /// The preview's size on a stage `stage_h` tall, fitted to the export's shape: it shrinks to
    /// fit short windows, and is capped so the gallery keeps its room in tall ones.
    pub fn phone_fitted(&self, stage: (f32, f32)) -> (f32, f32) {
        let o = &self.phone.options;
        let size = (mobile_export::clamped_side(o.width) as f32, mobile_export::clamped_side(o.height) as f32);
        let box_h = BOX.1.min((stage.1 - CAPTION_H).max(1.0));
        let f = Settings::fit(size, (BOX.0.min(stage.0), box_h));
        (f.0.floor(), f.1.floor())
    }

    /// Sends a new preview request when the plan or the preview's size changed.
    pub fn request_phone_preview(&mut self, shown: (u32, u32)) {
        let plan = self.phone_plan();
        let want = (plan.clone(), shown);
        if self.phone.sent.as_ref() == Some(&want) {
            return;
        }
        self.phone.generation += 1;
        let _ = self.jobs.send(Job::Phone { plan, shown, generation: self.phone.generation });
        self.phone.sent = Some(want);
    }

    fn phone_edit(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut MobileOptions)) {
        f(&mut self.phone.options);
        cx.notify();
    }

    // MARK: stage

    /// The phone preview and its caption (PhoneStage), with the gallery beside it.
    pub fn render_phone_stage(&mut self, stage: (f32, f32), cx: &mut Context<Self>) -> AnyElement {
        let fitted = self.phone_fitted(stage);
        let (w, h) = fitted;
        let o = self.phone.options;
        let radius = w * 0.12;
        let mut screen = div()
            .id("phone-preview")
            .role(Role::Image)
            .aria_label(tr!("phone-preview-label", scene = self.config().scene.title()))
            .relative()
            .w(px(w))
            .h(px(h))
            .bg(gpui_kit::black())
            .rounded(px(radius))
            .border_1()
            .border_color(theme::white(0.3))
            .overflow_hidden()
            .when_some(self.phone.preview.clone(), |d, image| d.child(img(image).size_full()));
        if self.phone.show_clock {
            screen = screen.child(clock_guide(fitted));
        }
        let (cw, ch) = (mobile_export::clamped_side(o.width) as i64, mobile_export::clamped_side(o.height) as i64);
        let caption = if o.smooth { tr!("phone-size-smooth", width = cw, height = ch) } else { tr!("phone-size", width = cw, height = ch) };
        let column = div()
            .flex_none()
            .flex()
            .flex_col()
            .child(screen)
            .child(
                div()
                    .h(px(CAPTION_H))
                    .flex()
                    .items_center()
                    .text_size(px(11.0))
                    .text_color(if self.caption_note().is_some_and(|n| n.1) { theme::warning() } else { theme::secondary() })
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(readable(match self.caption_note() {
                        Some((e, true)) => e,
                        _ => caption,
                    })),
            );
        // two thumbnail columns beside the preview, or one where two don't fit
        let thumb_w = self.thumb_size().0;
        let room = stage.0 - w - GALLERY_SPACING;
        let columns = if room >= thumb_w * 2.0 + 10.0 { 2 } else { 1 };
        let gallery = self.render_gallery(columns, cx);
        div()
            .flex()
            .gap(px(GALLERY_SPACING))
            .size_full()
            .child(column)
            .child(div().id("phone-gallery").flex_1().min_w(px(0.0)).h_full().overflow_y_scroll().child(gallery))
            .into_any_element()
    }

    // MARK: inspector

    pub fn phone_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            self.phone_device_group(window, cx).into_element(),
            self.phone_look_group(window, cx).into_element(),
            self.phone_export_group(cx).into_element(),
        ]
    }

    fn phone_device_group(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Group {
        let o = self.phone.options;
        let model = self.phone.model;
        let current = model.map_or(text("phone-custom-size").to_string(), |i| PHONES[i].name.to_string());
        let mut options: Vec<(String, bool)> =
            PHONES.iter().enumerate().map(|(i, p)| (p.name.to_string(), model == Some(i))).collect();
        options.push((text("phone-custom-size").into(), model.is_none()));
        let menu = self.phone_menu("phone-model", text("phone-model"), current, options, |this, i, window, cx| {
            if i < PHONES.len() {
                this.phone.model = Some(i);
                this.phone.options.width = PHONES[i].width;
                this.phone.options.height = PHONES[i].height;
            } else {
                this.phone.model = None;
                // the fields start from the size shown, not from an earlier custom size
                this.phone.size_inputs = None;
                this.ensure_size_inputs(window, cx);
            }
        }, cx);
        let mut rows = vec![row(text("phone-model"), None, menu)];
        if model.is_none() {
            self.ensure_size_inputs(window, cx);
            let (wi, hi) = self.phone.size_inputs.clone().expect("size inputs");
            rows.push(row(
                text("phone-size-in-pixels"),
                None,
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    // each field says what it is (PhoneTab.swift), the row's title being silent
                    .child(div().w(px(72.0)).child(Input::new(&wi).small().aria_label(text("phone-width"))))
                    .child("\u{d7}")
                    .child(div().w(px(72.0)).child(Input::new(&hi).small().aria_label(text("phone-height")))),
            ));
        } else {
            rows.push(row(
                text("phone-size-in-pixels"),
                None,
                // read with the row's title, which says what the numbers are (a label's text is
                // its value to AccessKit)
                div()
                    .id("phone-size")
                    .role(Role::Label)
                    .aria_value(tr!("phone-size-spoken", width = o.width as i64, height = o.height as i64))
                    .text_color(theme::secondary())
                    .child(tr!("phone-size", width = o.width as i64, height = o.height as i64)),
            ));
        }
        Group::titled(text("phone-iphone")).rows(rows)
    }

    /// The custom size's fields. The size follows the typing, always in range; the text stays as
    /// typed, since clamping it sooner would break up "1320" at "1".
    fn ensure_size_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.phone.size_inputs.is_some() {
            return;
        }
        let o = self.phone.options;
        let make = |value: u32, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).default_value(value.to_string()))
        };
        let wi = make(o.width, window, cx);
        let hi = make(o.height, window, cx);
        for (input, is_width) in [(wi.clone(), true), (hi.clone(), false)] {
            self.subscriptions.push(cx.subscribe(&input, move |this: &mut Settings, state, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    let text = state.read(cx).value();
                    if let Ok(v) = text.trim().parse::<u32>() {
                        let v = mobile_export::clamped_side(v);
                        this.phone_edit(cx, |o| if is_width { o.width = v } else { o.height = v });
                    }
                }
            }));
        }
        self.phone.size_inputs = Some((wi, hi));
    }

    fn phone_look_group(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Group {
        let o = self.phone.options;
        let desktop = self.config().pixel_size;
        let style = segmented(
            "phone-style",
            text("phone-style"),
            vec![(text("phone-dithered").into(), !o.smooth), (text("phone-smooth").into(), o.smooth)],
            false,
            cx.listener(|this: &mut Settings, i: &usize, _, cx| {
                let smooth = *i == 1;
                this.phone_edit(cx, |o| o.smooth = smooth);
            }),
        );
        let mut rows = vec![div().py(px(8.0)).flex().flex_col().gap(px(6.0)).child(text("phone-style")).child(style).into_any_element()];
        if !o.smooth {
            let auto = tr!("phone-pixel-auto", size = MobileOptions::auto_pixel_size(desktop));
            let current = if o.pixel_size == 0 { auto.clone() } else { tr!("tray-pixels", size = o.pixel_size) };
            let mut options = vec![(auto, o.pixel_size == 0)];
            options.extend(PIXEL_SIZES.iter().map(|n| (tr!("tray-pixels", size = *n), o.pixel_size == *n)));
            let menu = self.phone_menu("phone-pixel", text("phone-pixel-size"), current, options, |this, i, _, _| {
                this.phone.options.pixel_size = if i == 0 { 0 } else { PIXEL_SIZES[i - 1] };
            }, cx);
            rows.push(row(text("phone-pixel-size"), None, menu));
        }
        rows.push(self.value_slider_row(sliders::spec("framing.zoom"), o.framing.zoom, Rc::new(|this: &mut Settings, v, cx| {
            this.phone_edit(cx, |o| o.framing.zoom = v);
        }), window, cx));
        // hidden where the real sky is drawn: it moves the camera's aim, which that scene doesn't use
        let shift = sliders::spec("framing.shift");
        if shift.is_shown(self.config()) {
            rows.push(self.value_slider_row(shift, o.framing.shift, Rc::new(|this: &mut Settings, v, cx| {
                this.phone_edit(cx, |o| o.framing.shift = v);
            }), window, cx));
        }
        let clock_label = text("phone-clock");
        let clock = Switch::new("phone-clock").accessibility_label(clock_label).checked(self.phone.show_clock).color(theme::accent())
            .on_click(cx.listener(|this: &mut Settings, on: &bool, _, cx| {
                this.phone.show_clock = *on;
                cx.notify();
            }));
        let reset = o.framing.reset(self.config().scene);
        let reset_button = Button::new("phone-reset-framing")
            .label(text("phone-reset-framing"))
            .small()
            .disabled(o.framing == reset)
            .on_click(cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| {
                this.phone_edit(cx, |o| o.framing = reset);
            }));
        rows.push(row(clock_label, None, div().flex().items_center().gap(px(10.0)).child(clock)));
        rows.push(div().py(px(8.0)).flex().justify_end().child(reset_button).into_any_element());
        Group::titled(text("phone-look")).rows(rows).footer(text("phone-look-note"))
    }

    fn phone_export_group(&mut self, cx: &mut Context<Self>) -> Group {
        let busy = self.phone.busy;
        let o = self.phone.options;
        let still = Button::new("phone-save-still")
            .label(text("phone-save-still"))
            .small()
            .disabled(busy)
            .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, window, cx| this.phone_export(false, window, cx)));
        let speeds = [1.0, 2.0, 4.0];
        let motion = segmented(
            "phone-motion",
            text("phone-loop-motion"),
            speeds.iter().map(|s| (SharedString::from(tr!("value-multiplied", value = &s.to_string())), o.motion_speed == *s)).collect(),
            true,
            cx.listener(move |this: &mut Settings, i: &usize, _, cx| {
                let s = speeds[*i];
                this.phone_edit(cx, |o| o.motion_speed = s);
            }),
        );
        let movie = Button::new("phone-save-loop")
            .label(text("phone-save-loop"))
            .small()
            .disabled(busy)
            .tooltip(text("phone-save-loop.help"))
            .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, window, cx| this.phone_export(true, window, cx)));
        let mut rows = vec![
            row(text("phone-still"), None, still),
            row(text("phone-loop-motion"), Some(text("phone-loop-motion.help")),
                div().w(px(150.0)).child(motion)),
            row(text("phone-loop"), None, movie),
        ];
        if busy || !self.phone.status.is_empty() {
            let mut status = div().py(px(8.0)).flex().items_center().gap(px(10.0));
            if let Some(p) = self.phone.progress.filter(|_| busy) {
                status = status.child(
                    div()
                        .id("phone-progress")
                        .role(Role::ProgressIndicator)
                        .aria_label(text("phone-export-progress"))
                        .aria_min_numeric_value(0.0)
                        .aria_max_numeric_value(100.0)
                        .aria_numeric_value((p * 100.0).round())
                        .w(px(80.0))
                        .h(px(4.0))
                        .rounded_full()
                        .bg(theme::white(0.15))
                        .child(div().h_full().rounded_full().bg(theme::accent()).w(px(80.0 * p as f32))),
                );
            }
            rows.push(
                status
                    .child(div().flex_1().text_size(px(12.0)).text_color(theme::secondary()).child(readable(self.phone.status.clone())))
                    .into_any_element(),
            );
        }
        Group::titled(text("preset-export")).rows(rows).footer(text("phone-export-note"))
    }

    /// Asks where to save, then has the render thread write the still or the loop.
    fn phone_export(&mut self, movie: bool, window: &mut Window, cx: &mut Context<Self>) {
        // the dialog is open until it answers: busy keeps a second click from opening another
        if self.phone.busy {
            return;
        }
        let plan = self.phone_plan();
        let dir = crate::platform::pictures_dir();
        let (ext, label) = if movie { ("mp4", text("phone-mp4-video")) } else { ("png", text("phone-png-image")) };
        let suggested = format!("{}.{ext}", mobile_export::base_name(&plan));
        let dialog = crate::platform::save_dialog(crate::platform::window_owner(window), dir, suggested, label, ext);
        self.phone.busy = true;
        self.phone.progress = None;
        self.phone.status = text("phone-choosing").into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            // a dialog that fails is said so rather than treated as a cancel
            let chosen = match dialog.await {
                Ok(Ok(Some(path))) => deepfield::export_file::checked_extension(&path, ext).map(Some),
                Ok(Ok(None)) => Ok(None),
                Ok(Err(e)) => Err(e),
                Err(_) => Err(text("phone-dialog-closed").to_string()),
            };
            let path = match chosen {
                Ok(Some(path)) => path,
                // cancelled: nothing was asked of the renderer, so the tab is free again
                Ok(None) => {
                    let _ = this.update(cx, |this, cx| {
                        this.phone.busy = false;
                        this.phone.status.clear();
                        cx.notify();
                    });
                    return;
                }
                Err(e) => {
                    let _ = this.update(cx, |this, cx| {
                        this.phone.busy = false;
                        this.phone.status = tr!("phone-save-failed", error = &e.to_string());
                        cx.notify();
                    });
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                this.phone.busy = true;
                this.phone.progress = movie.then_some(0.0);
                this.phone.status = text(if movie { "phone-rendering-loop" } else { "phone-rendering-still" }).into();
                if this.jobs.send(Job::Export { plan, path, movie }).is_err() {
                    this.phone.busy = false;
                    this.phone.progress = None;
                    this.phone.status = tr!("phone-save-failed", error = text("phone-renderer-stopped"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The renderer stopped (a panic, a lost GPU device, no usable GPU): an export it was in the
    /// middle of will never finish, so stop waiting for it and say why.
    pub fn render_stopped(&mut self, reason: String) {
        if self.phone.busy {
            self.phone.busy = false;
            self.phone.progress = None;
            self.phone.status = tr!("phone-save-failed", error = &reason);
        }
    }

    /// A finished export: says so and shows the file in Explorer.
    pub fn phone_exported(&mut self, result: Result<PathBuf, String>) {
        self.phone.busy = false;
        self.phone.progress = None;
        match result {
            Ok(path) => {
                let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.phone.status = tr!("phone-saved", file = &name);
                crate::platform::reveal(&path);
            }
            Err(e) => self.phone.status = tr!("phone-save-failed", error = &e),
        }
    }

    /// A popup menu of choices that change the phone options.
    fn phone_menu(&mut self, key: &'static str, title: &str, current: String, options: Vec<(String, bool)>,
                  pick: impl Fn(&mut Settings, usize, &mut Window, &mut Context<Settings>) + 'static,
                  cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity().downgrade();
        let pick = Rc::new(pick);
        Button::new(SharedString::from(format!("menu-{key}")))
            .accessibility_label(menu_name(title, &current))
            .label(current)
            .ghost()
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |mut menu, _, _| {
                for (i, (title, checked)) in options.iter().enumerate() {
                    let view = view.clone();
                    let pick = pick.clone();
                    menu = menu.item(PopupMenuItem::new(title.clone()).checked(*checked).on_click(move |_, window, cx| {
                        let pick = pick.clone();
                        let _ = view.update(cx, |this, cx| {
                            pick(this, i, window, cx);
                            cx.notify();
                        });
                    }));
                }
                menu
            })
            .into_any_element()
    }
}

/// Roughly where the Lock Screen puts the date and the time.
fn clock_guide(size: (f32, f32)) -> Div {
    let (w, h) = size;
    // the text follows the height, until a custom size narrower than any iPhone would cut it off
    let scale = h.min(w * 2.2);
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .pt(px(h * 0.1))
        .text_color(theme::white(0.85))
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().text_size(px(scale * 0.022)).child(crate::platform::lock_screen_date()))
        .child(div().text_size(px(scale * 0.12)).line_height(px(scale * 0.14)).child("9:41"))
}
