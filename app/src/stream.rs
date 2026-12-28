//! The stream window: only the avatar on a plain background, for OBS and similar programs.
//!
//! PRIVACY: nothing else may ever appear in it: no controls, messages, names or addresses.
use crate::picture::Picture;
use eframe::egui::{self, Color32, ViewportBuilder, ViewportId};
use proto::{Look, Motion};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

/// Not in any avatar, so that OBS can remove them. Which one suits depends on the chosen colours.
pub const BACKGROUNDS: [(&str, Color32); 3] = [("Green", Color32::from_rgb(0, 255, 0)), ("Blue", Color32::from_rgb(0, 0, 255)),
                                               ("Magenta", Color32::from_rgb(255, 0, 255))];

pub struct Stream(Arc<Mutex<Window>>);

struct Window {
    open: bool,
    background: Color32,
    picture: Picture,
    look: watch::Receiver<Look>,
    motion: watch::Receiver<Motion>,
}

impl Stream {
    pub fn new(look: watch::Receiver<Look>, motion: watch::Receiver<Motion>) -> Stream {
        let picture = Picture::new(look.borrow().character);
        Stream(Arc::new(Mutex::new(Window { open: false, background: BACKGROUNDS[0].1, picture, look, motion })))
    }

    pub fn controls(&self, ui: &mut egui::Ui) {
        let mut win = self.0.lock().unwrap();
        ui.horizontal(|ui| {
            ui.label("For OBS");
            let text = if win.open { "Close stream window" } else { "Open stream window" };
            if ui.button(text).clicked() {
                win.open = !win.open;
            }
            for (name, color) in BACKGROUNDS {
                ui.selectable_value(&mut win.background, color, name);
            }
        });
    }

    /// Call on every frame of the main window. The stream window repaints by itself.
    pub fn show(&self, ctx: &egui::Context) {
        if !self.0.lock().unwrap().open {
            return;
        }
        let window = self.0.clone();
        let builder = ViewportBuilder::default().with_title("Minterface stream").with_inner_size([720.0, 720.0]).with_min_inner_size([200.0, 200.0]);
        ctx.show_viewport_deferred(ViewportId::from_hash_of("stream"), builder, move |ui, _| {
            let mut guard = window.lock().unwrap();
            let win = &mut *guard;
            if ui.input(|i| i.viewport().close_requested()) {
                win.open = false;
                ui.ctx().request_repaint_of(ViewportId::ROOT);
            }
            let (look, motion) = (win.look.borrow().clone(), *win.motion.borrow());
            win.picture.show(ui, ui.ctx().content_rect(), &look, &motion, win.background, 0.0);
        });
    }
}
