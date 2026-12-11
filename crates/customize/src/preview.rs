//! The stage preview's frames, drawn without rendering the window's contents again. A frame
//! arrives up to 30 times a second; it goes into `PreviewFrame`, an entity of its own, and
//! `Shell`, the window's top view, paints it over the place `Settings` left for it. `Settings` is
//! a cached view, so a new frame doesn't run its render (the inspector, the gallery, the
//! schedule's status), only the shell's few lines.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::Settings;

/// The newest preview frame, and the ones it replaced, which the window frees on its next tick.
#[derive(Default)]
pub struct PreviewFrame {
    image: Option<Arc<RenderImage>>,
    retired: Vec<Arc<RenderImage>>,
}

impl PreviewFrame {
    pub fn show(&mut self, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        if let Some(old) = self.image.replace(image) {
            self.retired.push(old);
        }
        cx.notify();
    }

    /// No frame to show (the renderer stopped), so the box shows why instead.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if let Some(old) = self.image.take() {
            self.retired.push(old);
            cx.notify();
        }
    }

    pub fn take_retired(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.retired)
    }
}

/// Where `Settings` laid out the preview (the frame's box, the part of the window its parents
/// leave visible, and its corner radius), recorded as it lays it out. A cached `Settings` keeps
/// its layout, so the last place recorded stays right.
#[derive(Clone, Default)]
pub struct PreviewSlot(Rc<Cell<Option<(Bounds<Pixels>, Bounds<Pixels>, Pixels)>>>);

impl PreviewSlot {
    /// No preview on show (the Phone section draws its own).
    pub fn clear(&self) {
        self.0.set(None);
    }

    /// An empty element the frame's size that records where it lands.
    pub fn element(&self, w: f32, h: f32, radius: f32) -> impl IntoElement {
        let slot = self.0.clone();
        canvas(move |bounds, window, _| slot.set(Some((bounds, window.content_mask().bounds, px(radius)))), |_, _, _, _| {})
            .w(px(w))
            .h(px(h))
    }

    fn paint(&self, image: Arc<RenderImage>, window: &mut Window) {
        if let Some((bounds, visible, radius)) = self.0.get() {
            // painted over the whole window, so clipped to where the stage shows it
            window.with_content_mask(Some(ContentMask { bounds: visible }), |window| {
                let _ = window.paint_image(bounds, bounds, Corners::all(radius), image, 0, false);
            });
        }
    }
}

/// The window's top view: `Settings`, cached, with the preview frame painted over it.
pub struct Shell {
    settings: Entity<Settings>,
    frame: Entity<PreviewFrame>,
    slot: PreviewSlot,
}

impl Shell {
    pub fn new(settings: Entity<Settings>, cx: &App) -> Shell {
        let s = settings.read(cx);
        Shell { frame: s.frame.clone(), slot: s.slot.clone(), settings }
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let image = self.frame.read(cx).image.clone();
        let slot = self.slot.clone();
        div()
            .size_full()
            .relative()
            .child(AnyView::from(self.settings.clone()).cached(StyleRefinement::default().size_full()))
            .when_some(image, |d, image| {
                d.child(
                    canvas(|_, _, _| {}, move |_, _, window, _| slot.paint(image, window))
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full(),
                )
            })
    }
}
