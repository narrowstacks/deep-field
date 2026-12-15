//! The inspector's building blocks, after Controls.swift and Theme.swift: grouped boxes with a
//! small monospaced caps header, rows with a title on the left and the control on the right,
//! sliders with their value beside them, segmented pickers and color swatches.

use std::rc::Rc;

use deepfield::config::{Frequency, WallpaperConfig};
use deepfield::palette::Rgb;
use deepfield::sliders::SliderSpec;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::date_picker::{DatePicker, DatePickerEvent, DatePickerState};
use gpui_kit::component::time_field::TimePrecision;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::Sizable;
use gpui_kit::accesskit::Toggled;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use deepfield::text::text;
use deepfield::tr;

use crate::app::Settings;
use crate::theme;

/// One of the core's sliders (`deepfield::sliders`) bound to its number in the config.
pub struct BoundSlider {
    pub spec: &'static SliderSpec,
    pub get: fn(&WallpaperConfig) -> f64,
    pub set: fn(&mut WallpaperConfig, f64),
}

/// `slider!("diskSize", disk_size)`: the core's slider `diskSize`, bound to `disk_size`.
#[macro_export]
macro_rules! slider {
    ($id:expr, $field:ident) => {
        $crate::controls::BoundSlider {
            spec: deepfield::sliders::spec($id),
            get: |c| c.$field,
            set: |c, v| c.$field = v,
        }
    };
}

/// A group of rows in a box, with a header above and a note below (a grouped Form section).
pub struct Group {
    pub header: Option<AnyElement>,
    pub rows: Vec<AnyElement>,
    pub footer: Option<SharedString>,
}

impl Group {
    pub fn new(header: impl Into<Option<AnyElement>>) -> Group {
        Group { header: header.into(), rows: Vec::new(), footer: None }
    }
    pub fn titled(title: &str) -> Group {
        Group::new(Some(group_header(title).into_any_element()))
    }
    pub fn row(mut self, row: AnyElement) -> Group {
        self.rows.push(row);
        self
    }
    pub fn rows(mut self, rows: impl IntoIterator<Item = AnyElement>) -> Group {
        self.rows.extend(rows);
        self
    }
    pub fn footer(mut self, text: impl Into<SharedString>) -> Group {
        self.footer = Some(text.into());
        self
    }
    pub fn into_element(self) -> AnyElement {
        let n = self.rows.len();
        let rows = self.rows.into_iter().enumerate().map(|(i, r)| {
            div()
                .mx(px(10.0))
                .when(i + 1 < n, |d| d.border_b_1().border_color(theme::white(0.07)))
                .child(r)
        });
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .when_some(self.header, |d, h| d.child(div().px(px(10.0)).child(h)))
            .when(n > 0, |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .bg(theme::group_bg())
                        .border_1()
                        .border_color(theme::white(0.07))
                        .rounded(px(7.0))
                        .children(rows),
                )
            })
            .when_some(self.footer, |d, f| d.child(footer_text(f)))
            .into_any_element()
    }
}

/// A group title: small monospaced caps in the secondary color, a heading to a screen reader
/// (which gets the title as written, not the spaced caps drawn).
pub fn group_header(title: &str) -> Stateful<Div> {
    caps_header(title)
        .id(SharedString::from(format!("heading-{title}")))
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(title.to_string())
}

/// The group title's look alone, for a header that's a button of its own.
pub fn caps_header(title: &str) -> Div {
    div()
        .font_family(crate::platform::fonts().mono)
        .text_size(px(10.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::secondary())
        .child(spaced_caps(title))
}

/// Caps with a little letter spacing, which GPUI text doesn't set on its own.
fn spaced_caps(title: &str) -> String {
    title.to_uppercase().chars().map(|c| c.to_string()).collect::<Vec<_>>().join("\u{200a}")
}

/// Text a screen reader can read. GPUI leaves text without an id out of the accessibility tree,
/// so a note or a status made of a plain string is silent; the text itself serves as the id.
pub fn readable(text: impl Into<SharedString>) -> Text {
    let text: SharedString = text.into();
    Text::new(ElementId::Name(text.clone()), text)
}

/// A heading as a screen reader sees it, its look left to the caller.
pub fn heading(id: &'static str, text: impl Into<SharedString>, level: usize) -> Stateful<Div> {
    let text: SharedString = text.into();
    div().id(id).role(Role::Heading).aria_level(level).aria_label(text.clone()).child(text)
}

pub fn footer_text(text: impl Into<SharedString>) -> Div {
    div().px(px(10.0)).text_size(px(12.0)).text_color(theme::secondary()).child(readable(text))
}

/// A title on the left, a control on the right. The title stays out of the accessibility tree,
/// as on the Mac: each control is named after it, so a screen reader doesn't say it twice.
pub fn row(title: impl Into<SharedString>, help: Option<&'static str>, control: impl IntoElement) -> AnyElement {
    let title: SharedString = title.into();
    let id = SharedString::from(format!("row-{title}"));
    div()
        .min_h(px(38.0))
        .py(px(6.0))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .child(label(id, title, help))
        .child(control)
        .into_any_element()
}

fn label(id: SharedString, title: SharedString, help: Option<&'static str>) -> AnyElement {
    match help {
        Some(h) => div()
            .id(id)
            .flex_shrink_0()
            .child(title)
            .tooltip(move |window, cx| Tooltip::new(h).build(window, cx))
            .into_any_element(),
        None => div().flex_shrink_0().child(title).into_any_element(),
    }
}

/// Builds its element when it renders, with the window at hand: a control that draws its own
/// focus ring has to ask the window whether it has the focus.
#[derive(IntoElement)]
pub struct WithWindow(Box<Build>);

type Build = dyn FnOnce(&mut Window, &mut App) -> AnyElement;

/// Picks item `i` of a `KeyGroup`.
pub type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

impl WithWindow {
    pub fn new(build: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static) -> WithWindow {
        WithWindow(Box::new(build))
    }
}

impl RenderOnce for WithWindow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

/// `n` focus handles for the control keyed `key`, kept for as long as it keeps rendering, so
/// focus stays on an item while the view draws it again.
pub fn focus_handles(key: impl Into<SharedString>, n: usize, window: &mut Window, cx: &mut App) -> Rc<[FocusHandle]> {
    let key: SharedString = key.into();
    let state = window.use_keyed_state(ElementId::Name(format!("{key}-focus").into()), cx, |_, _| Vec::<FocusHandle>::new());
    state.update(cx, |handles, cx| {
        handles.truncate(n);
        while handles.len() < n {
            handles.push(cx.focus_handle());
        }
    });
    state.read(cx).iter().cloned().collect()
}

/// A focus handle for the lone control keyed `key`, a Tab stop in the window's order.
pub fn tab_stop(key: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> FocusHandle {
    focus_handles(key, 1, window, cx)[0].clone().tab_index(0).tab_stop(true)
}

const RING_W: f32 = 2.0;

/// Rings `el` in the accent while `handle` has the focus and the keyboard put it there, so Tab
/// shows where it landed and a click leaves no ring behind. `radius` and `border` are the
/// element's own; the ring sits `gap` px outside its edge, or inside it when negative, where a
/// scroll view around it would clip a ring outside.
pub fn focus_ring<E: ParentElement>(el: E, handle: &FocusHandle, radius: f32, border: f32, gap: f32, window: &Window) -> E {
    if !handle.is_focused(window) || !window.last_input_was_keyboard() {
        return el;
    }
    // an absolute child is placed from its parent's padding box, inside the border
    let o = -(border + gap + RING_W);
    el.child(
        div()
            .absolute()
            .top(px(o))
            .left(px(o))
            .right(px(o))
            .bottom(px(o))
            .border_2()
            .border_color(theme::accent())
            .rounded(px((radius + gap + RING_W).max(0.0))),
    )
}

/// The item an arrow key, Home or End moves to from item `i` of `n`, laid out `columns` to a
/// row (0 for one line, where Up and Down step like Left and Right). A radio group wraps around
/// at its ends, as Windows' do; a list stays at its end.
pub fn arrow_target(key: &str, i: usize, n: usize, columns: usize, wrap: bool) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let step = match (key, columns) {
        ("left", _) => -1,
        ("right", _) => 1,
        ("up", 0) => -1,
        ("down", 0) => 1,
        ("up", c) => -(c as isize),
        ("down", c) => c as isize,
        ("home", _) => return Some(0),
        ("end", _) => return Some(n - 1),
        _ => return None,
    };
    let j = i as isize + step;
    if wrap {
        Some(j.rem_euclid(n as isize) as usize)
    } else {
        Some(if (0..n as isize).contains(&j) { j as usize } else { i })
    }
}

/// A group of items the keyboard moves through with the arrow keys, picking as it goes (a radio
/// group, a row of tabs, the scene list). Only the picked item is a Tab stop, so Tab passes over
/// the group in one step, as it does over a Windows radio group.
pub struct KeyGroup {
    pub handles: Rc<[FocusHandle]>,
    /// the item Tab lands on: the picked one, or the first when none is
    pub stop: usize,
    pub columns: usize,
    pub wrap: bool,
    pub pick: Pick,
}

impl KeyGroup {
    pub fn new(key: impl Into<SharedString>, n: usize, picked: Option<usize>, window: &mut Window, cx: &mut App,
               pick: Pick) -> KeyGroup {
        KeyGroup { handles: focus_handles(key, n, window, cx), stop: picked.unwrap_or(0), columns: 0, wrap: true, pick }
    }

    /// Item `i`, focusable and ringed (`radius`, `border` and `gap` as `focus_ring` takes them).
    /// Space and Enter click it, which GPUI does for any focused element with a click handler.
    pub fn item(&self, el: Stateful<Div>, i: usize, radius: f32, border: f32, gap: f32, window: &Window) -> Stateful<Div> {
        let handle = self.handle(i);
        focus_ring(self.focusable(el, i), &handle, radius, border, gap, window)
    }

    /// Item `i`'s focus handle, a Tab stop when it's the picked item.
    pub fn handle(&self, i: usize) -> FocusHandle {
        self.handles[i].clone().tab_index(0).tab_stop(i == self.stop)
    }

    /// Item `i` focusable and stepped by the arrow keys, for a caller that rings a part of it.
    pub fn focusable(&self, el: Stateful<Div>, i: usize) -> Stateful<Div> {
        let (handles, pick, columns, wrap) = (self.handles.clone(), self.pick.clone(), self.columns, self.wrap);
        el.track_focus(&self.handle(i)).on_key_down(move |e: &KeyDownEvent, window, cx| {
            if e.keystroke.modifiers.modified() {
                return;
            }
            let Some(j) = arrow_target(&e.keystroke.key, i, handles.len(), columns, wrap) else { return };
            cx.stop_propagation();
            if j != i {
                pick(j, window, cx);
                handles[j].focus(window, cx);
            }
        })
    }
}

/// A segmented picker; `on_select` gets the index picked. To a screen reader it's a group of
/// radio buttons named `label`, which is what the Mac's segmented Picker reads as.
pub fn segmented(id: &'static str, label: impl Into<SharedString>, items: Vec<(SharedString, bool)>, small: bool,
                 on_select: impl Fn(&usize, &mut Window, &mut App) + 'static) -> AnyElement {
    segments(id, label.into(), items, small, false, on_select)
}

/// `segmented` read as a row of tabs, for the section picker, which switches what the inspector
/// shows rather than setting a value.
pub fn segmented_tabs(id: &'static str, label: impl Into<SharedString>, items: Vec<(SharedString, bool)>,
                      on_select: impl Fn(&usize, &mut Window, &mut App) + 'static) -> AnyElement {
    segments(id, label.into(), items, false, true, on_select)
}

fn segments(id: &'static str, label: SharedString, items: Vec<(SharedString, bool)>, small: bool, tabs: bool,
            on_select: impl Fn(&usize, &mut Window, &mut App) + 'static) -> AnyElement {
    let on_select = Rc::new(on_select);
    let count = items.len();
    let picked = items.iter().position(|(_, selected)| *selected);
    WithWindow::new(move |window, cx| {
        let pick = on_select.clone();
        let keys = KeyGroup::new(id, count, picked, window, cx, Rc::new(move |i, window, cx| pick(&i, window, cx)));
        div()
            .id(id)
            .role(if tabs { Role::TabList } else { Role::RadioGroup })
            .aria_label(label)
            .w_full()
            .flex()
            .p(px(2.0))
            .gap(px(2.0))
            .rounded(px(6.0))
            .bg(theme::control_bg())
            .border_1()
            .border_color(theme::white(0.06))
            .children(items.into_iter().enumerate().map(|(i, (title, selected))| {
                let on_select = on_select.clone();
                let item = div()
                    .id(SharedString::from(format!("{id}-{i}")))
                    .aria_label(title.clone())
                    .aria_position_in_set(i + 1)
                    .aria_size_of_set(count);
                // a tab says it's selected (and its Ctrl+1 to Ctrl+6 key, since only the section
                // picker is tabs); a radio button says it's checked, which Windows reads as the
                // selected item of its group
                let item = if tabs {
                    item.role(Role::Tab).aria_selected(selected).aria_keyshortcuts(format!("Control+{}", i + 1))
                } else {
                    item.role(Role::RadioButton).aria_toggled(if selected { Toggled::True } else { Toggled::False })
                };
                let item = item
                    .flex_1()
                    .min_w(px(0.0))
                    .h(px(if small { 20.0 } else { 24.0 }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.0))
                    .text_size(px(if small { 11.0 } else { 12.5 }))
                    .whitespace_nowrap()
                    .when(selected, |d| d.bg(theme::control_selected()).text_color(theme::text()).font_weight(FontWeight::MEDIUM))
                    .when(!selected, |d| d.text_color(theme::white(0.75)).hover(|s| s.bg(theme::white(0.05))).cursor_pointer())
                    .child(title)
                    .on_click(move |_, window, cx| on_select(&i, window, cx));
                // the ring hugs the segment, inside the picker's own padding
                keys.item(item, i, 4.0, 0.0, 0.0, window)
            }))
            .into_any_element()
    })
    .into_any_element()
}

/// A popup button's accessible name: the row's title, then the choice it shows, the order
/// VoiceOver reads the Mac's pop-up buttons in. GPUI's button holds no value of its own, so the
/// choice goes in the name; Voice Access still finds it by either word.
pub fn menu_name(title: &str, current: &str) -> String {
    format!("{title}, {current}")
}

pub fn to_hsla(c: Rgb) -> Hsla {
    Rgba { r: c.r.clamp(0.0, 1.0), g: c.g.clamp(0.0, 1.0), b: c.b.clamp(0.0, 1.0), a: 1.0 }.into()
}

/// Picks are stored to three decimals, like the Mac's.
pub fn from_hsla(h: Hsla) -> Rgb {
    let c = h.to_rgb();
    let r = |v: f32| (v.clamp(0.0, 1.0) * 1000.0).round() / 1000.0;
    deepfield::palette::rgb(r(c.r), r(c.g), r(c.b))
}

fn close(a: Rgb, b: Rgb) -> bool {
    (a.r - b.r).abs() < 0.004 && (a.g - b.g).abs() < 0.004 && (a.b - b.b).abs() < 0.004
}

/// Live Earth's moment (Unix seconds) as the picker's local date and time, to the minute.
mod moment {
    use jiff::civil::{DateTime, Weekday};
    use jiff::tz::{Disambiguation, TimeZone};
    use jiff::Timestamp;

    /// Unix seconds as a local date and time, to the minute (the picker works in minutes).
    pub fn local(unix: f64) -> Option<DateTime> {
        let t = Timestamp::from_second(unix.floor() as i64).ok()?.to_zoned_datetime(TimeZone::system()).datetime();
        t.with().second(0).subsec_nanosecond(0).build().ok()
    }

    /// A local time back as Unix seconds. One in the hour skipped in spring moves on by the
    /// gap, as the schedule's times do; one in the repeated autumn hour is its first time.
    pub fn unix(t: DateTime) -> Option<f64> {
        let zoned = TimeZone::system().to_ambiguous_zoned_datetime(t).disambiguate(Disambiguation::Compatible).ok()?;
        Some(zoned.timestamp().as_second() as f64)
    }

    /// The schedule's day number (1 = Sunday) as jiff's.
    pub fn weekday(day: i64) -> Weekday {
        [Weekday::Sunday, Weekday::Monday, Weekday::Tuesday, Weekday::Wednesday, Weekday::Thursday, Weekday::Friday, Weekday::Saturday]
            [((day - 1).rem_euclid(7)) as usize]
    }

    #[cfg(test)]
    mod tests {
        use jiff::civil::date;
        use jiff::tz::{Disambiguation, TimeZone};

        #[test]
        fn a_moment_comes_back_to_the_minute() {
            // 2024-03-20 12:00:42 UTC, away from any zone's clock change
            let t = 1_710_936_042.0;
            assert_eq!(super::unix(super::local(t).unwrap()), Some(t - 42.0));
            assert_eq!(super::weekday(1), jiff::civil::Weekday::Sunday);
            assert_eq!(super::weekday(7), jiff::civil::Weekday::Saturday);
        }

        #[test]
        fn a_skipped_time_moves_on_and_a_repeated_one_is_its_first() {
            // the same rule unix() applies, in a zone with known changes: New York skipped
            // 2:00 to 3:00 on 2024-03-10 and repeated 1:00 to 2:00 on 2024-11-03
            let ny = TimeZone::get("America/New_York").unwrap();
            let at = |d| ny.to_ambiguous_zoned_datetime(d).disambiguate(Disambiguation::Compatible).unwrap();
            assert_eq!(at(date(2024, 3, 10).at(2, 30, 0, 0)).datetime(), date(2024, 3, 10).at(3, 30, 0, 0));
            assert_eq!(at(date(2024, 11, 3).at(1, 30, 0, 0)).offset().seconds(), -4 * 3600);
        }
    }
}

pub struct Swatch {
    pub name: &'static str,
    pub colors: Vec<Rgb>,
    pub selected: bool,
    pub apply: Rc<dyn Fn(&mut WallpaperConfig)>,
}

impl Settings {
    /// Renders the window again whenever `state` changes. The window's view is cached
    /// (`preview.rs`), so a control whose state lives in an entity of its own (a slider being
    /// dragged, a color picker opening) shows its change only when its view is told.
    pub fn redraw_with<T: 'static>(&mut self, state: &Entity<T>, cx: &mut Context<Self>) {
        self.subscriptions.push(cx.observe(state, |_, _, cx| cx.notify()));
    }

    /// A slider the config can't hide. One it can goes through `push_slider` instead; the core's
    /// test `the_apps_name_real_sliders` checks every call site, so this only guards new code in
    /// debug builds.
    pub fn slider_row(&mut self, s: BoundSlider, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        debug_assert!(s.spec.shows.is_none(), "{} can be hidden; add it with push_slider", s.spec.id);
        let value = (s.get)(self.config());
        let set = s.set;
        self.value_slider_row(s.spec, value, Rc::new(move |this: &mut Settings, v, cx: &mut Context<Settings>| {
            this.edit(cx, |c| set(c, v));
        }), window, cx)
    }

    /// Adds a slider to `rows` unless the config hides it.
    pub fn push_slider(&mut self, rows: &mut Vec<AnyElement>, s: BoundSlider, window: &mut Window, cx: &mut Context<Self>) {
        if !s.spec.is_shown(self.config()) {
            return;
        }
        let value = (s.get)(self.config());
        let set = s.set;
        rows.push(self.value_slider_row(s.spec, value, Rc::new(move |this: &mut Settings, v, cx: &mut Context<Settings>| {
            this.edit(cx, |c| set(c, v));
        }), window, cx));
    }

    /// A slider for any number, not only one in the config (the Phone section's framing).
    pub fn value_slider_row(&mut self, s: &'static SliderSpec, value: f64,
                            on_change: Rc<dyn Fn(&mut Settings, f64, &mut Context<Settings>)>,
                            window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (lo, hi) = (s.lo as f32, s.hi as f32);
        // 0 for a smooth slider: arrow keys then move a hundredth of the range, as on the Mac
        let step = s.widget_step();
        let tolerance = s.sync_tolerance();
        let existing = self.sliders.get(s.id).filter(|e| {
            let st = e.read(cx);
            st.min_value() == lo && st.max_value() == hi
        });
        let state = match existing {
            Some(e) => {
                let e = e.clone();
                if (e.read(cx).value().start() - value as f32).abs() > tolerance {
                    e.update(cx, |st, cx| st.set_value(value as f32, window, cx));
                }
                e
            }
            None => {
                let e = cx.new(|_| SliderState::new().min(lo).max(hi).step(step).default_value(value as f32));
                self.redraw_with(&e, cx);
                self.subscriptions.push(cx.subscribe(&e, move |this: &mut Settings, _, ev: &SliderEvent, cx| {
                    // the slider works in f32; four decimals keep the saved file readable
                    let v = match ev {
                        SliderEvent::Change(v) | SliderEvent::Release(v) => (v.start() as f64 * 1e4).round() / 1e4,
                    };
                    on_change(this, v, cx);
                }));
                self.sliders.insert(s.id, e.clone());
                e
            }
        };
        let control = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().w(px(150.0)).child(Slider::new(&state).accessibility_label(s.title())))
            .child(
                div()
                    .w(px(56.0))
                    .flex()
                    .justify_end()
                    .text_color(theme::secondary())
                    .whitespace_nowrap()
                    .child(s.text(value)),
            );
        row(s.title(), s.help(), control)
    }

    pub fn toggle_row(&mut self, key: &'static str, title: impl Into<SharedString>, value: bool,
                      set: fn(&mut WallpaperConfig, bool), help: Option<&'static str>, cx: &mut Context<Self>) -> AnyElement {
        let title: SharedString = title.into();
        let switch = Switch::new(SharedString::from(format!("switch-{key}")))
            .accessibility_label(title.clone())
            .checked(value)
            .color(theme::accent())
            .on_click(cx.listener(move |this: &mut Settings, on: &bool, _, cx| {
                let on = *on;
                this.edit(cx, |c| set(c, on));
            }));
        row(title, help, switch)
    }

    /// A popup menu of named options.
    pub fn picker_row<T: Copy + PartialEq + 'static>(&mut self, key: &'static str, title: impl Into<SharedString>,
                                                      value: T, options: &'static [T], name: fn(T) -> &'static str,
                                                      set: fn(&mut WallpaperConfig, T), help: Option<&'static str>,
                                                      cx: &mut Context<Self>) -> AnyElement {
        let title: SharedString = title.into();
        let names: Vec<(String, bool)> = options.iter().map(|o| (name(*o).to_string(), *o == value)).collect();
        let picker = self.menu_button(key, &title, name(value).to_string(), names, move |c, i| set(c, options[i]), cx);
        row(title, help, picker)
    }

    /// A popup menu whose current entry is worked out by the caller (presets with a Custom entry).
    pub fn menu_button(&mut self, key: &'static str, title: &str, current: String, options: Vec<(String, bool)>,
                       pick: impl Fn(&mut WallpaperConfig, usize) + 'static, cx: &mut Context<Self>) -> AnyElement {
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
                    menu = menu.item(PopupMenuItem::new(title.clone()).checked(*checked).on_click(move |_, _, cx| {
                        let pick = pick.clone();
                        let _ = view.update(cx, |this, cx| this.edit(cx, |c| pick(c, i)));
                    }));
                }
                menu
            })
            .into_any_element()
    }

    /// Frequency segments stacked under their title, so they fit the inspector's width.
    pub fn frequency_row(&mut self, key: &'static str, title: &'static str, value: Frequency,
                         set: fn(&mut WallpaperConfig, Frequency), help: Option<&'static str>,
                         cx: &mut Context<Self>) -> AnyElement {
        let items = Frequency::ALL.iter().map(|f| (SharedString::from(f.title()), *f == value)).collect();
        let seg = segmented(key, title, items, false, cx.listener(move |this: &mut Settings, i: &usize, _, cx| {
            let f = Frequency::ALL[*i];
            this.edit(cx, |c| set(c, f));
        }));
        div()
            .py(px(8.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(label(SharedString::from(format!("row-{key}")), title.into(), help))
            .child(seg)
            .into_any_element()
    }

    /// A segmented picker under its title (pixel size, color levels).
    pub fn segmented_row(&mut self, key: &'static str, title: &'static str, items: Vec<(String, bool)>,
                         pick: impl Fn(&mut WallpaperConfig, usize) + 'static, cx: &mut Context<Self>) -> AnyElement {
        let items = items.into_iter().map(|(t, s)| (SharedString::from(t), s)).collect();
        let seg = segmented(key, title, items, false, cx.listener(move |this: &mut Settings, i: &usize, _, cx| {
            let i = *i;
            this.edit(cx, |c| pick(c, i));
        }));
        div().py(px(8.0)).flex().flex_col().gap(px(6.0)).child(title).child(seg).into_any_element()
    }

    /// A stepper for the whole-number setting `key`, over the core's range for it.
    pub fn stepper_row(&mut self, key: &'static str, label_text: String, value: i64,
                       set: fn(&mut WallpaperConfig, i64), help: Option<&'static str>, cx: &mut Context<Self>) -> AnyElement {
        let deepfield::sliders::StepperSpec { lo, hi, .. } = *deepfield::sliders::stepper(key);
        // "Gaps: 3" is the row's label; the number is the stepper's value
        let noun = label_text.split(':').next().unwrap_or(&label_text).trim().to_string();
        // GPUI-base's plain button, which tells a screen reader when it's disabled. It stays out
        // of Tab order: the keyboard steps the spin button around it with the arrow keys, as a
        // Windows spin box does, and screen readers and Voice Access reach it by its name.
        let button = |id: String, text: &'static str, name: String, enabled: bool, delta: i64, cx: &mut Context<Self>| {
            gpui_kit::base::Button::new(SharedString::from(id))
                .accessibility_label(name)
                .focusable(false)
                .disabled(!enabled)
                .w(px(28.0))
                .h(px(22.0))
                .text_size(px(14.0))
                .rounded(px(5.0))
                .text_color(if enabled { theme::text() } else { theme::white(0.25) })
                .when(enabled, |d| d.cursor_pointer().hover(|s| s.bg(theme::white(0.08))))
                .child(text)
                .on_click(cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| {
                    this.edit(cx, |c| set(c, (value + delta).clamp(lo, hi)));
                }))
        };
        // a spin button, as the Mac's Stepper reads: assistive technology steps it with its
        // Increment and Decrement actions as well as through the two buttons
        let view = cx.entity().downgrade();
        let to = move |target: i64| {
            let view = view.clone();
            move |cx: &mut App| {
                let _ = view.update(cx, |this, cx| this.edit(cx, |c| set(c, target.clamp(lo, hi))));
            }
        };
        let step = |delta: i64| {
            let to = to(value + delta);
            move |_: Option<&gpui_kit::accesskit::ActionData>, _: &mut Window, cx: &mut App| to(cx)
        };
        let (increment, decrement) = (step(1), step(-1));
        let (up, down, first, last) = (to(value + 1), to(value - 1), to(lo), to(hi));
        let minus = button(format!("{key}-minus"), "\u{2212}", tr!("customize-decrease", noun = &noun), value > lo, -1, cx);
        let plus = button(format!("{key}-plus"), "+", tr!("customize-increase", noun = &noun), value < hi, 1, cx);
        let control = WithWindow::new(move |window, cx| {
            let handle = tab_stop(format!("{key}-stepper"), window, cx);
            let el = div()
                .id(SharedString::from(format!("{key}-stepper")))
                .role(Role::SpinButton)
                .aria_label(noun.clone())
                .aria_numeric_value(value as f64)
                .aria_min_numeric_value(lo as f64)
                .aria_max_numeric_value(hi as f64)
                .aria_numeric_value_step(1.0)
                .on_a11y_action(AccessibleAction::Increment, increment)
                .on_a11y_action(AccessibleAction::Decrement, decrement)
                .track_focus(&handle)
                .on_key_down(move |e: &KeyDownEvent, _, cx| {
                    if e.keystroke.modifiers.modified() {
                        return;
                    }
                    match e.keystroke.key.as_str() {
                        "up" | "right" => up(cx),
                        "down" | "left" => down(cx),
                        "home" => first(cx),
                        "end" => last(cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                })
                .flex()
                .items_center()
                .rounded(px(5.0))
                .bg(theme::control_bg())
                .child(minus)
                .child(div().w(px(1.0)).h(px(14.0)).bg(theme::white(0.12)))
                .child(plus);
            focus_ring(el, &handle, 5.0, 0.0, 1.0, window).into_any_element()
        });
        row(label_text, help, control)
    }

    pub fn color_row(&mut self, key: &'static str, title: &'static str, value: Rgb,
                     set: fn(&mut WallpaperConfig, Rgb), window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = match self.colors.get(key) {
            Some(e) => {
                let e = e.clone();
                let shown = e.read(cx).value().map(from_hsla);
                if !shown.is_some_and(|s| close(s, value)) {
                    e.update(cx, |st, cx| st.set_value(to_hsla(value), window, cx));
                }
                e
            }
            None => {
                let e = cx.new(|cx| ColorPickerState::new(window, cx).default_value(to_hsla(value)));
                self.redraw_with(&e, cx);
                self.subscriptions.push(cx.subscribe(&e, move |this: &mut Settings, _, ev: &ColorPickerEvent, cx| {
                    if let ColorPickerEvent::Change(Some(h)) = ev {
                        let v = from_hsla(*h);
                        this.edit(cx, |c| set(c, v));
                    }
                }));
                self.colors.insert(key, e.clone());
                e
            }
        };
        // GPUI's color picker holds no value for a screen reader, so its name carries the color
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let hex = format!("#{:02X}{:02X}{:02X}", byte(value.r), byte(value.g), byte(value.b));
        row(title, None, ColorPicker::new(&state).small().accessibility_label(format!("{title}, {hex}")))
    }

    /// Color presets as swatch buttons, three to a row. To a screen reader they're radio buttons
    /// named "<name> colors" (ColorsTab.swift's label, the shown name first for Voice Access),
    /// the one the colors match checked.
    pub fn swatch_grid(&mut self, key: &'static str, items: Vec<Swatch>, cx: &mut Context<Self>) -> AnyElement {
        let count = items.len();
        let picked = items.iter().position(|item| item.selected);
        let apply = Rc::new(cx.listener(|this: &mut Settings, apply: &Rc<dyn Fn(&mut WallpaperConfig)>, _, cx| {
            let apply = apply.clone();
            this.edit(cx, move |c| apply(c));
        }));
        WithWindow::new(move |window, cx| {
            let applies: Vec<_> = items.iter().map(|item| item.apply.clone()).collect();
            let pick = apply.clone();
            let keys = KeyGroup::new(format!("{key}-swatches"), count, picked, window, cx,
                                     Rc::new(move |i, window, cx| pick(&applies[i], window, cx)));
            let cells: Vec<AnyElement> = items
                .into_iter()
                .enumerate()
                .map(|(i, item)| {
                    let apply = apply.clone();
                    let preset = item.apply.clone();
                    let cell = div()
                        .id(SharedString::from(format!("{key}-swatch-{i}")))
                        .role(Role::RadioButton)
                        .aria_label(tr!("customize-swatch-label", name = item.name))
                        .aria_toggled(if item.selected { Toggled::True } else { Toggled::False })
                        .aria_position_in_set(i + 1)
                        .aria_size_of_set(count)
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .bg(theme::white(0.06))
                        .border_color(if item.selected { theme::accent() } else { theme::white(0.1) })
                        // the thicker selected border takes from the padding, so nothing shifts
                        .when(item.selected, |d| d.border_2().p(px(5.0)))
                        .when(!item.selected, |d| d.border_1().p(px(6.0)).hover(|s| s.bg(theme::white(0.1))))
                        .cursor_pointer()
                        .child(div().flex().flex_none().children(
                            item.colors.iter().map(|c| div().w(px(10.0)).h(px(10.0)).bg(to_hsla(*c))),
                        ))
                        .child(div().text_size(px(11.0)).whitespace_nowrap().overflow_hidden().text_ellipsis().child(item.name))
                        .on_click(move |_, window, cx| apply(&preset, window, cx));
                    // a pixel clear of the swatch, so it reads apart from the picked one's border
                    keys.item(cell, i, 0.0, if item.selected { 2.0 } else { 1.0 }, 1.0, window).into_any_element()
                })
                .collect();
            let mut rows = Vec::new();
            let mut it = cells.into_iter().peekable();
            while it.peek().is_some() {
                let mut row: Vec<AnyElement> = it.by_ref().take(3).collect();
                while row.len() < 3 {
                    row.push(div().flex_1().into_any_element());
                }
                rows.push(div().flex().gap(px(6.0)).children(row));
            }
            div()
                .id(SharedString::from(format!("{key}-swatches")))
                .role(Role::RadioGroup)
                .aria_label(text("customize-color-presets"))
                .py(px(8.0))
                .flex()
                .flex_col()
                .gap(px(6.0))
                .children(rows)
                .into_any_element()
        })
        .into_any_element()
    }

    /// Live Earth's frozen moment, picked as a local date and time, with Now beside it.
    pub fn moment_row(&mut self, unix: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let local = moment::local(unix);
        let state = match &self.moment {
            Some(e) => {
                let e = e.clone();
                // a moment set elsewhere (Now, a preset) shows here; the picker works in minutes
                if e.read(cx).date_time().start() != local {
                    if let Some(v) = local {
                        e.update(cx, |st, cx| st.set_date_time(v, window, cx));
                    }
                }
                e
            }
            None => {
                let first = moment::weekday(crate::platform::first_weekday());
                let e = cx.new(|cx| {
                    let mut st = DatePickerState::new(window, cx).time_precision(TimePrecision::Minute).first_day_of_week(first);
                    if let Some(v) = local {
                        st.set_date_time(v, window, cx);
                    }
                    st
                });
                self.redraw_with(&e, cx);
                self.subscriptions.push(cx.subscribe(&e, |this: &mut Settings, _, ev: &DatePickerEvent, cx| {
                    let DatePickerEvent::Change(v) = ev;
                    // a minute the setting already shows (seconds left out) isn't a change
                    let Some(picked) = v.start().filter(|p| moment::local(this.config().earth_frozen_time) != Some(*p)) else { return };
                    if let Some(t) = moment::unix(picked) {
                        this.edit(cx, |c| c.earth_frozen_time = t);
                    }
                }));
                self.moment = Some(e.clone());
                e
            }
        };
        let now = Button::new("earth-now")
            .label(text("customize-now"))
            .small()
            .accessibility_label(text("customize-now.label"))
            .on_click(cx.listener(|this: &mut Settings, _: &ClickEvent, _, cx| {
                this.edit(cx, |c| c.earth_frozen_time = deepfield::scenes::live_earth::now().round());
            }));
        let control = div().flex().items_center().gap(px(6.0)).child(DatePicker::new(&state).small().w(px(170.0))).child(now);
        row(text("customize-moment"), None, control)
    }

    /// A row of small buttons after a title (framing presets, shuffles, seeds).
    pub fn buttons_row(&mut self, title: impl Into<SharedString>, buttons: Vec<(&'static str, Rc<dyn Fn(&mut Settings, &mut Context<Settings>)>)>,
                       cx: &mut Context<Self>) -> AnyElement {
        let title: SharedString = title.into();
        let controls = div().flex().gap(px(6.0)).children(buttons.into_iter().map(|(text, action)| {
            Button::new(SharedString::from(format!("btn-{title}-{text}")))
                .label(text)
                .small()
                .on_click(cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| action(this, cx)))
        }));
        row(title, None, controls)
    }
}

impl Settings {
    /// Starts `kind` now in the preview and the running wallpaper, or says why a sky event would
    /// be hidden right now (behind the scene's bodies, or in too bright a sky) instead.
    pub fn show_me(&mut self, kind: deepfield::events::Kind, started: String) {
        let c = self.config().clone();
        let aspects = crate::platform::monitor_aspects();
        // the moment the wallpaper is showing, or the preview's when it isn't running
        let at = deepfield::demo::wallpaper_elapsed().unwrap_or(300.0);
        match deepfield::sky_cover::hidden_reason(kind, &c, &aspects, at) {
            Some(reason) => self.flash(reason),
            None => {
                deepfield::demo::request(kind.id);
                self.flash(started);
            }
        }
    }

    /// A small Show Me button.
    pub fn demo_button(&mut self, id: SharedString, title: &'static str, name: String, kind: deepfield::events::Kind,
                       started: String, cx: &mut Context<Self>) -> Button {
        Button::new(id)
            .label(title)
            .accessibility_label(name)
            .xsmall()
            .on_click(cx.listener(move |this: &mut Settings, _: &ClickEvent, _, cx| {
                this.show_me(kind, started.clone());
                cx.notify();
            }))
    }

    /// Buttons that start a scene's events now, two to a row (DemoGrid).
    pub fn demo_grid(&mut self, demos: &[(&'static str, deepfield::events::Kind)], cx: &mut Context<Self>) -> AnyElement {
        let mut grid = div().grid().grid_cols(2).gap(px(6.0));
        for (title, kind) in demos {
            // "Comet Impact" starts as "Comet impact started"
            let mut chars = title.chars();
            let first: String = chars.next().into_iter().collect();
            let started = tr!("customize-demo-started", name = &format!("{first}{}", chars.as_str().to_lowercase()));
            let id = SharedString::from(format!("demo-{}", kind.id));
            // the Mac reads "Show Me, Comet Impact"; the shown title leads here, as Voice Access
            // goes by the words on the button
            let name = tr!("customize-show-me-named", title = *title);
            grid = grid.child(self.demo_button(id, title, name, *kind, started, cx).w_full());
        }
        div()
            .py(px(8.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().text_color(theme::secondary()).child(text("customize-show-me-heading")))
            .child(grid)
            .into_any_element()
    }

    /// Frequency segments with a Show Me button beside the title (FrequencyRow with `demo`).
    pub fn frequency_demo_row(&mut self, key: &'static str, title: &'static str, value: Frequency,
                              set: fn(&mut WallpaperConfig, Frequency), kind: deepfield::events::Kind, name: &'static str,
                              cx: &mut Context<Self>) -> AnyElement {
        let items = Frequency::ALL.iter().map(|f| (SharedString::from(f.title()), *f == value)).collect();
        let seg = segmented(key, title, items, false, cx.listener(move |this: &mut Settings, i: &usize, _, cx| {
            let f = Frequency::ALL[*i];
            this.edit(cx, |c| set(c, f));
        }));
        // "Show Me, Supernovae", as on the Mac, so each row's Show Me button can be told apart
        let button = self.demo_button(SharedString::from(format!("demo-{key}")), text("customize-show-me"),
                                      tr!("customize-show-me-for", title = title), kind,
                                      tr!("customize-demo-started", name = name), cx);
        div()
            .py(px(8.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(div().flex().items_center().justify_between().child(title).child(button))
            .child(seg)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::arrow_target;

    #[test]
    fn arrows_step_a_radio_group_around_its_ends() {
        assert_eq!(arrow_target("right", 0, 3, 0, true), Some(1));
        assert_eq!(arrow_target("down", 2, 3, 0, true), Some(0));
        assert_eq!(arrow_target("left", 0, 3, 0, true), Some(2));
        assert_eq!(arrow_target("end", 0, 3, 0, true), Some(2));
        assert_eq!(arrow_target("tab", 0, 3, 0, true), None);
        assert_eq!(arrow_target("right", 0, 0, 0, true), None);
    }

    #[test]
    fn arrows_move_through_a_grid_and_stop_at_its_edges() {
        // 7 cells, 5 to a row
        assert_eq!(arrow_target("down", 1, 7, 5, false), Some(6));
        assert_eq!(arrow_target("down", 3, 7, 5, false), Some(3));
        assert_eq!(arrow_target("up", 6, 7, 5, false), Some(1));
        assert_eq!(arrow_target("left", 0, 7, 5, false), Some(0));
        assert_eq!(arrow_target("home", 4, 7, 5, false), Some(0));
    }
}
