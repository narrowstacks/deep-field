//! The Presets menu (UI/PresetsMenu.swift and the panels in UI/PresetDialogs.swift): apply a
//! saved preset, save the current settings, import and export `.deepfield` files, rename,
//! choose which bring Live Earth's place, or delete.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use deepfield::presets::{UserPreset, FILE_EXTENSION};
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::{Sizable, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use deepfield::text::text;
use deepfield::tr;

use crate::app::Settings;
use crate::render::Job;
use crate::theme;

const PLACE_TITLE: &str = "preset-include-place";

/// The files Import offers: presets, and plain JSON, which the Mac offers too.
const FILE_TYPES: &[&str] = &[FILE_EXTENSION, "json"];

/// How wide the still in the open-preset dialog is, in points.
const PREVIEW_W: f32 = 360.0;

/// A preset read from a file, shown in a dialog before it is applied or added.
pub struct PresetPreview {
    pub preset: UserPreset,
    /// its still, once the render thread has made it
    pub image: Option<std::sync::Arc<RenderImage>>,
    /// which request the still answers
    pub generation: u64,
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// A dialog's body text.
fn note(text: impl Into<SharedString>) -> Div {
    div().text_size(px(12.5)).text_color(theme::secondary()).child(crate::controls::readable(text))
}

/// How a dialog's action button looks, and which button Enter presses.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    /// filled; Enter does it
    Normal,
    /// red; Enter does it (the Mac's Delete)
    Destructive,
    /// red, with Cancel filled and Enter cancelling, for a choice that can't be undone (the
    /// Mac's Replace), so pressing Enter twice never makes it
    CancelFirst,
}

/// Cancel and the dialog's own action, at the bottom right.
fn footer(ok: &'static str, action: Action, on_ok: Rc<dyn Fn(&mut Window, &mut App)>) -> Div {
    let cancel = Button::new("cancel").label(text("customize-cancel")).small().on_click(|_, window, cx| window.close_dialog(cx));
    let ok_button = Button::new("ok").label(ok).small().on_click(move |_, window, cx| on_ok(window, cx));
    let (cancel, ok_button) = match action {
        Action::Normal => (cancel, ok_button.primary()),
        Action::Destructive => (cancel, ok_button.danger()),
        Action::CancelFirst => (cancel.primary(), ok_button.danger()),
    };
    div().flex().justify_end().gap(px(8.0)).child(cancel).child(ok_button)
}

impl Settings {
    /// The menu button: the current preset's name, or "Presets".
    pub fn render_presets_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.presets.current(self.config()).map(|p| p.id.clone());
        let preset_name = current.as_ref().and_then(|id| self.presets.by_id(id)).map(|p| p.name.clone());
        let label = preset_name.clone().unwrap_or_else(|| text("tray-presets").to_string());
        // named "Presets" whatever it shows, with the current preset after it (PresetsMenu.swift's
        // label and value)
        let name = preset_name.map_or_else(|| text("tray-presets").to_string(), |n| crate::controls::menu_name(text("tray-presets"), &n));
        let list: Rc<Vec<(String, String, bool)>> =
            Rc::new(self.presets.presets().iter().map(|p| (p.id.clone(), p.name.clone(), p.includes_place)).collect());
        let problem = self.presets.problem();
        let view = cx.entity().downgrade();
        // each entry runs `f` on the window's view, with the window
        let act = move |f: Rc<dyn Fn(&mut Settings, &mut Window, &mut Context<Settings>)>| {
            let view = view.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let f = f.clone();
                let _ = view.update(cx, |this, cx| f(this, window, cx));
            }
        };
        Button::new("presets-menu")
            .accessibility_label(name)
            .label(label)
            .ghost()
            .small()
            .dropdown_caret(true)
            .tooltip(text("preset-menu.help"))
            .dropdown_menu(move |mut menu, window, cx| {
                if list.is_empty() {
                    menu = menu.item(PopupMenuItem::label(text("tray-no-presets")));
                }
                for (id, name, _) in list.iter() {
                    let id = id.clone();
                    menu = menu.item(PopupMenuItem::new(name.clone()).checked(current.as_ref() == Some(&id)).on_click(act(Rc::new(
                        move |this, _, cx| this.apply_preset(&id, cx),
                    ))));
                }
                // entries or a whole file this version can't read, which saving leaves alone
                if let Some(p) = &problem {
                    menu = menu.item(PopupMenuItem::label(p.clone()));
                }
                menu = menu.separator();
                menu = menu.item(PopupMenuItem::new(text("preset-save-current")).on_click(act(Rc::new(|this, w, cx| this.prompt_save_preset(w, cx)))));
                menu = menu.item(PopupMenuItem::new(text("preset-import")).on_click(act(Rc::new(|this, w, cx| this.prompt_import_presets(w, cx)))));
                let (l, a) = (list.clone(), act.clone());
                menu = menu.submenu(text("preset-export"), window, cx, move |mut m, _, _| {
                    m = m.item(PopupMenuItem::new(text("preset-export-current")).on_click(a(Rc::new(|this, w, cx| this.prompt_export_preset(None, w, cx)))));
                    if !l.is_empty() {
                        m = m.separator();
                    }
                    for (id, name, _) in l.iter() {
                        let id = id.clone();
                        m = m.item(PopupMenuItem::new(tr!("preset-named-item", name = name)).on_click(a(Rc::new(move |this, w, cx| this.prompt_export_preset(Some(&id), w, cx)))));
                    }
                    m
                });
                if !list.is_empty() {
                    let (l, a) = (list.clone(), act.clone());
                    menu = menu.submenu(text("preset-rename"), window, cx, move |mut m, _, _| {
                        for (id, name, _) in l.iter() {
                            let id = id.clone();
                            m = m.item(PopupMenuItem::new(tr!("preset-named-item", name = name)).on_click(a(Rc::new(move |this, w, cx| this.prompt_rename_preset(&id, w, cx)))));
                        }
                        m
                    });
                    let (l, a) = (list.clone(), act.clone());
                    menu = menu.submenu(text("preset-include-place-menu"), window, cx, move |mut m, _, _| {
                        for (id, name, on) in l.iter() {
                            let (id, on) = (id.clone(), *on);
                            m = m.item(PopupMenuItem::new(name.clone()).checked(on).on_click(a(Rc::new(move |this, _, cx| {
                                if let Err(e) = this.presets.set_includes_place(&id, !on) {
                                    this.flash(e);
                                }
                                cx.notify();
                            }))));
                        }
                        m
                    });
                    let (l, a) = (list.clone(), act.clone());
                    menu = menu.submenu(text("preset-delete"), window, cx, move |mut m, _, _| {
                        for (id, name, _) in l.iter() {
                            let id = id.clone();
                            m = m.item(PopupMenuItem::new(tr!("preset-named-item", name = name)).on_click(a(Rc::new(move |this, w, cx| this.confirm_delete_preset(&id, w, cx)))));
                        }
                        m
                    });
                }
                menu
            })
            .into_any_element()
    }

    pub fn apply_preset(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(p) = self.presets.by_id(id).cloned() else { return };
        self.edit(cx, |c| *c = p.applied(c));
        self.flash(tr!("preset-applied", name = &p.name));
    }

    /// Asks for a name, then saves the current settings under it, asking again before replacing one.
    pub(crate) fn prompt_save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.presets.unused_name(self.config().scene.title());
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name).placeholder(text("preset-name")));
        // off to start with, since the place can be this computer's location
        let place = Rc::new(Cell::new(false));
        let first = Cell::new(true);
        let view = cx.entity().downgrade();
        let save: Rc<dyn Fn(&mut Window, &mut App)> = {
            let (input, place) = (input.clone(), place.clone());
            Rc::new(move |window, cx| {
                let typed = input.read(cx).value().trim().to_string();
                let place = place.get();
                let _ = view.update(cx, |this, cx| {
                    let name = if typed.is_empty() { this.presets.unused_name(text("preset-untitled")) } else { typed };
                    if let Some(existing) = this.presets.named(&name).cloned() {
                        // the replace question goes over this dialog; Cancel there comes back here
                        this.confirm_replace_preset(existing, place, window, cx);
                    } else {
                        window.close_dialog(cx);
                        this.save_preset(&name, place, cx);
                    }
                });
            })
        };
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                input.focus_handle(cx).focus(window, cx);
            }
            let p = place.clone();
            let s = save.clone();
            dialog
                .title(text("preset-save-title"))
                .w(px(380.0))
                .on_ok(move |_, window, cx| {
                    s(window, cx);
                    false
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(note(text("preset-save-note")))
                        .child(Input::new(&input).aria_label(text("preset-name")))
                        .child(Checkbox::new("preset-place").label(text(PLACE_TITLE)).checked(place.get()).tooltip(text("preset-include-place.help")).on_click(
                            move |on, window, _| {
                                p.set(*on);
                                window.refresh();
                            },
                        )),
                )
                .footer(footer(text("preset-save"), Action::Normal, save.clone()))
        });
    }

    fn save_preset(&mut self, name: &str, include_place: bool, cx: &mut Context<Self>) {
        let c = self.config().clone();
        match self.presets.save_current(name, &c, Some(include_place)) {
            Ok(p) => self.flash(tr!("preset-saved", name = &p.name)),
            Err(e) => self.flash(tr!("preset-save-failed", error = &e.to_string())),
        }
        cx.notify();
    }

    fn confirm_replace_preset(&mut self, existing: UserPreset, place: bool, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let name = existing.name.clone();
        let replace: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |window, cx| {
            // this question, then the naming one under it
            window.close_dialog(cx);
            window.close_dialog(cx);
            let _ = view.update(cx, |this, cx| this.save_preset(&name, place, cx));
        });
        let title = tr!("preset-replace-title", name = &existing.name);
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(title.clone())
                .w(px(380.0))
                // Enter cancels
                .on_ok(|_, _, _| true)
                .child(note(text("preset-replace-note")))
                .footer(footer(text("preset-replace"), Action::CancelFirst, replace.clone()))
        });
    }

    fn prompt_rename_preset(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.presets.by_id(id).cloned() else { return };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(p.name.clone()));
        let problem: Rc<Cell<Option<&'static str>>> = Rc::new(Cell::new(None));
        let first = Cell::new(true);
        let view = cx.entity().downgrade();
        let id = id.to_string();
        let rename: Rc<dyn Fn(&mut Window, &mut App)> = {
            let (input, problem) = (input.clone(), problem.clone());
            Rc::new(move |window, cx| {
                let name = input.read(cx).value().to_string();
                let renamed = view
                    .update(cx, |this, cx| {
                        let result = this.presets.rename(&id, &name);
                        let ok = matches!(result, Ok(true));
                        if let Err(e) = result {
                            this.flash(tr!("preset-rename-failed", error = &e.to_string()));
                        } else if !ok {
                            problem.set(Some(if name.trim().is_empty() {
                                text("preset-name-empty")
                            } else {
                                text("preset-name-taken")
                            }));
                        }
                        cx.notify();
                        ok
                    })
                    .unwrap_or(true);
                if renamed {
                    window.close_dialog(cx);
                } else {
                    window.refresh();
                }
            })
        };
        window.open_dialog(cx, move |dialog, window, cx| {
            if first.replace(false) {
                input.focus_handle(cx).focus(window, cx);
            }
            let r = rename.clone();
            dialog
                .title(text("preset-rename-title"))
                .w(px(340.0))
                .on_ok(move |_, window, cx| {
                    r(window, cx);
                    false
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .child(Input::new(&input).aria_label(text("preset-name")))
                        .children(problem.get().map(|p| note(p).text_color(theme::warning()))),
                )
                .footer(footer(text("preset-rename"), Action::Normal, rename.clone()))
        });
    }

    fn confirm_delete_preset(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(p) = self.presets.by_id(id).cloned() else { return };
        let view = cx.entity().downgrade();
        let id = id.to_string();
        let delete: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |window, cx| {
            window.close_dialog(cx);
            let _ = view.update(cx, |this, cx| {
                if let Err(e) = this.presets.delete(&id) {
                    this.flash(tr!("preset-delete-failed", error = &e.to_string()));
                }
                cx.notify();
            });
        });
        let title = tr!("preset-delete-title", name = &p.name);
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .title(title.clone())
                .w(px(340.0))
                .on_ok({
                    let d = delete.clone();
                    move |_, window, cx| {
                        d(window, cx);
                        false
                    }
                })
                .child(note(text("preset-delete-note")))
                .footer(footer(text("preset-delete"), Action::Destructive, delete.clone()))
        });
    }

    /// Asks for `.deepfield` files. One is shown in a dialog first (`open_preset_file`); several
    /// are added as they are, as on the Mac.
    pub(crate) fn prompt_import_presets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let owner = crate::platform::window_owner(window);
        let dialog = crate::platform::open_dialog(owner, crate::platform::documents_dir(), text("preset-file-type"), FILE_TYPES, true);
        cx.spawn_in(window, async move |this, cx| {
            let paths = match dialog.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Ok(None)) | Err(_) => return,
                // no dialog of the system's own: GPUI's, which can't limit the files to presets
                Ok(Err(_)) => {
                    let Ok(asked) = this.update(cx, |_, cx| {
                        cx.prompt_for_paths(PathPromptOptions {
                            files: true,
                            directories: false,
                            multiple: true,
                            prompt: Some(text("preset-import-prompt").into()),
                        })
                    }) else {
                        return;
                    };
                    let Ok(Ok(Some(paths))) = asked.await else { return };
                    paths
                }
            };
            let _ = this.update_in(cx, |this, window, cx| {
                if let [path] = &paths[..] {
                    this.open_preset_file(path.clone(), window, cx);
                } else {
                    this.import_presets(paths, cx);
                }
            });
        })
        .detach();
    }

    fn import_presets(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut failed = Vec::new();
        for path in &paths {
            if let Err(e) = self.presets.import_file(path) {
                failed.push((file_name(path), e));
            }
        }
        if !failed.is_empty() {
            let names: Vec<_> = failed.iter().map(|f| f.0.as_str()).collect();
            // the first reason: a file that isn't a preset, or a list that can't be saved
            self.flash(tr!("preset-import-failed", files = &names.join(", "), error = &failed[0].1.to_string()));
        }
        cx.notify();
    }

    /// Shows the preset in `path` (Import with one file, or a file opened from the file manager)
    /// with a still of its look over the current settings, and asks whether to apply it, only add
    /// it to the presets, or do neither.
    pub(crate) fn open_preset_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let preset = match deepfield::presets::read_file(&path) {
            Ok(p) => p,
            Err(e) => {
                self.flash(tr!("preset-import-failed", files = &file_name(&path), error = &e));
                cx.notify();
                return;
            }
        };
        // a dialog already open for another file goes, and its still with it
        if let Some(old) = self.preset_preview.take() {
            self.retired.extend(old.image);
            window.close_dialog(cx);
        }
        // the shape of the display, at the dialog's width, one shaded pixel per point as the
        // gallery's stills are
        let screen = (self.screen.0.max(1) as f32, self.screen.1.max(1) as f32);
        let size = (PREVIEW_W, (PREVIEW_W * screen.1 / screen.0).round().clamp(80.0, PREVIEW_W));
        let s = window.scale_factor();
        let mut config = preset.applied(&self.still_base());
        config.pixel_size = 1;
        self.preset_preview_generation += 1;
        let generation = self.preset_preview_generation;
        let _ = self.jobs.send(Job::PresetStill {
            config,
            cells: (size.0 as u32, size.1 as u32),
            shown: ((size.0 * s).round() as u32, (size.1 * s).round() as u32),
            generation,
        });
        self.preset_preview = Some(PresetPreview { preset: preset.clone(), image: None, generation });

        let view = cx.entity().downgrade();
        // Apply, or Add to Presets: the preset is added either way, under a new name if its own is taken
        let finish = move |apply: bool| -> Rc<dyn Fn(&mut Window, &mut App)> {
            let view = view.clone();
            Rc::new(move |window, cx| {
                // before the dialog closes, since closing it lets the preset go (`on_close` below)
                let _ = view.update(cx, |this, cx| this.finish_preset_preview(generation, apply, cx));
                window.close_dialog(cx);
            })
        };
        let (apply, add) = (finish(true), finish(false));
        let view = cx.entity().downgrade();
        // Cancel, Escape or the close button: nothing is added
        let closed: Rc<dyn Fn(&mut App)> = {
            let view = view.clone();
            Rc::new(move |cx| {
                let _ = view.update(cx, |this, _| {
                    if let Some(p) = this.preset_preview.take_if(|p| p.generation == generation) {
                        this.retired.extend(p.image);
                    }
                });
            })
        };
        let title = tr!("preset-open-title", name = &preset.name);
        let scene = tr!("preset-open-scene", scene = preset.config.scene.title());
        let label = tr!("preset-preview-label", name = &preset.name);
        let place = preset.includes_place;
        window.open_dialog(cx, move |dialog, _, cx| {
            let image = view.upgrade().and_then(|v| v.read(cx).preset_preview.as_ref().filter(|p| p.generation == generation)?.image.clone());
            let (cancel, add_button, apply_button) = (
                Button::new("cancel").label(text("customize-cancel")).small().on_click({
                    let closed = closed.clone();
                    move |_, window, cx| {
                        closed(cx);
                        window.close_dialog(cx);
                    }
                }),
                Button::new("add").label(text("preset-open-add")).small().on_click({
                    let add = add.clone();
                    move |_, window, cx| add(window, cx)
                }),
                Button::new("apply").label(text("preset-open-apply")).small().primary().on_click({
                    let apply = apply.clone();
                    move |_, window, cx| apply(window, cx)
                }),
            );
            let on_close = closed.clone();
            dialog
                .title(title.clone())
                .w(px(PREVIEW_W + 48.0))
                .on_close(move |_, _, cx| on_close(cx))
                .on_ok({
                    let apply = apply.clone();
                    move |_, window, cx| {
                        apply(window, cx);
                        false
                    }
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            // black while the still is made, as the gallery's empty cells are
                            div()
                                .id("preset-preview")
                                .w(px(size.0))
                                .h(px(size.1))
                                .bg(gpui_kit::black())
                                .rounded(px(4.0))
                                .overflow_hidden()
                                .aria_label(label.clone())
                                .when_some(image, |d, i| d.child(img(i).w(px(size.0)).h(px(size.1)))),
                        )
                        .child(note(scene.clone()))
                        .when(place, |d| d.child(note(text("preset-open-place"))))
                        .child(note(text("preset-open-note"))),
                )
                .footer(div().flex().justify_end().gap(px(8.0)).child(cancel).child(add_button).child(apply_button))
        });
    }

    /// Adds the preset the dialog showed, and applies it with `apply`.
    fn finish_preset_preview(&mut self, generation: u64, apply: bool, cx: &mut Context<Self>) {
        let Some(shown) = self.preset_preview.take().filter(|p| p.generation == generation) else { return };
        self.retired.extend(shown.image);
        match self.presets.add(shown.preset) {
            Ok(p) if apply => self.apply_preset(&p.id, cx),
            Ok(p) => self.flash(tr!("preset-added", name = &p.name)),
            Err(e) => self.flash(tr!("preset-save-failed", error = &e)),
        }
        cx.notify();
    }

    /// Exports a preset, or the current settings when `id` is None: first whether to bring the
    /// place (the Mac's save panel has that checkbox), then where.
    pub(crate) fn prompt_export_preset(&mut self, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let preset = match id.and_then(|id| self.presets.by_id(id)) {
            Some(p) => p.clone(),
            None => {
                let c = self.config().clone();
                let name = self.presets.current(&c).map_or(c.scene.title().to_string(), |p| p.name.clone());
                UserPreset::new(&name, c)
            }
        };
        let place = Rc::new(Cell::new(false));
        let view = cx.entity().downgrade();
        let choose: Rc<dyn Fn(&mut Window, &mut App)> = {
            let (preset, place) = (preset.clone(), place.clone());
            Rc::new(move |window, cx| {
                window.close_dialog(cx);
                let (preset, place) = (preset.clone(), place.get());
                let _ = view.update(cx, |this, cx| this.export_preset_to_file(preset, place, window, cx));
            })
        };
        let title = tr!("preset-export-title", name = &preset.name);
        window.open_dialog(cx, move |dialog, _, _| {
            let p = place.clone();
            let c = choose.clone();
            dialog
                .title(title.clone())
                .w(px(380.0))
                .on_ok(move |_, window, cx| {
                    c(window, cx);
                    false
                })
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(note(text("preset-export-note")))
                        .child(Checkbox::new("export-place").label(text(PLACE_TITLE)).checked(place.get()).tooltip(text("preset-include-place.help")).on_click(
                            move |on, window, _| {
                                p.set(*on);
                                window.refresh();
                            },
                        )),
                )
                .footer(footer(text("preset-save-as"), Action::Normal, choose.clone()))
        });
    }

    fn export_preset_to_file(&mut self, preset: UserPreset, include_place: bool, window: &mut Window, cx: &mut Context<Self>) {
        let dir = crate::platform::documents_dir();
        // Windows file names can't hold these
        let safe: String = preset.name.chars().map(|ch| if r#"<>:"/\|?*"#.contains(ch) { '-' } else { ch }).collect();
        let suggested = format!("{safe}.{FILE_EXTENSION}");
        let owner = crate::platform::window_owner(window);
        let dialog = crate::platform::save_dialog(owner, dir.clone(), suggested.clone(), text("preset-file-type"), FILE_EXTENSION);
        cx.spawn(async move |this, cx| {
            let chosen = match dialog.await {
                Ok(Ok(path)) => path,
                Err(_) => return,
                // no dialog of the system's own: GPUI's, which shows every file type
                Ok(Err(_)) => {
                    let Ok(asked) = this.update(cx, |_, cx| cx.prompt_for_new_path(&dir, Some(&suggested))) else { return };
                    let Ok(Ok(path)) = asked.await else { return };
                    path
                }
            };
            let Some(mut path) = chosen else { return };
            if path.extension().is_none() {
                path.set_extension(FILE_EXTENSION);
            }
            let written = std::fs::write(&path, preset.file_data(include_place));
            let _ = this.update(cx, |this, cx| {
                match written {
                    Ok(()) => this.flash(tr!("preset-exported", name = &preset.name)),
                    Err(e) => this.flash(tr!("preset-export-failed", error = &e.to_string())),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
