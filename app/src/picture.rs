//! The avatar as shown in this app: in the main window and in the stream window.
use crate::player::Player;
use eframe::egui::{self, Color32};
use proto::{Character, Look, Motion};
use std::time::Duration;

pub struct Picture {
    pub player: Player,
    character: Character,
    texture: Option<egui::TextureHandle>,
}

impl Picture {
    pub fn new(character: Character) -> Picture {
        Picture { player: Player::new(character), character, texture: None }
    }

    /// Fills `area` and keeps it moving.
    pub fn show(&mut self, ui: &egui::Ui, area: egui::Rect, look: &Look, motion: &Motion, background: Color32, corners: f32) {
        if self.character != look.character {
            self.player = Player::new(look.character);
            self.character = look.character;
        }
        let p = ui.painter_at(area);
        p.rect_filled(area, corners, background);
        self.player.step(motion, ui.input(|i| i.stable_dt).min(0.1));
        let side = area.width().min(area.height());
        let pixels = (side * ui.ctx().pixels_per_point()).clamp(1.0, 1080.0) as u32;
        if let Some(pix) = self.player.draw(pixels, look) {
            let image = egui::ColorImage::from_rgba_premultiplied([pixels as usize; 2], pix.data());
            let texture = self.texture.get_or_insert_with(|| ui.ctx().load_texture("avatar", egui::ColorImage::default(), Default::default()));
            texture.set(image, Default::default());
            let place = egui::Align2::CENTER_BOTTOM.anchor_size(area.center_bottom(), egui::vec2(side, side));
            p.image(texture.id(), place, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        if !look.say.is_empty() {
            let font = egui::FontId::proportional((side / 28.0).max(16.0));
            let text = p.layout(look.say.clone(), font, Color32::from_rgb(0x1c, 0x2b, 0x33), area.width() * 0.8);
            let bubble = egui::Align2::CENTER_BOTTOM.anchor_size(area.center_bottom() - egui::vec2(0.0, 16.0), text.size());
            p.rect_filled(bubble.expand(8.0), 10.0, Color32::WHITE);
            p.galley(bubble.min, text, Color32::BLACK);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
    }
}
