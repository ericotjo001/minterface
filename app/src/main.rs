// No console window on Windows for a GUI app (remove this line if appinfo::CONSOLE).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! The host's window: set up an avatar, go live, move it with the mouse and keyboard.
mod face;
mod settings;

use appinfo::{config, paths};
use eframe::egui::{self, Color32, Key, RichText, Sense};
use host::{Show, Status};
use proto::{Mood, MAX_SAY_CHARS};
use settings::Settings;
use std::time::Duration;

const MOODS: [(Mood, &str, Key); 4] = [
    (Mood::Calm, "1 Calm", Key::Num1),
    (Mood::Happy, "2 Happy", Key::Num2),
    (Mood::Surprised, "3 Surprised", Key::Num3),
    (Mood::Sad, "4 Sad", Key::Num4),
];

struct Studio {
    set: Settings,
    draft: String,
    show: Option<Show>,
    /// Seconds (egui time) until which the mouth moves after saying something.
    talk_until: f64,
    problem: String,
}

impl Studio {
    fn setup(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("setup").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            let label = ui.label("Your name");
            ui.add(egui::TextEdit::singleline(&mut self.set.name).char_limit(24).hint_text("e.g. abc")).labelled_by(label.id);
            self.set.name.make_ascii_lowercase();
            ui.end_row();
            let label = ui.label("Seats");
            ui.add(egui::DragValue::new(&mut self.set.seats).range(1..=500)).labelled_by(label.id);
            ui.end_row();
            let label = ui.label("Server");
            ui.add(egui::TextEdit::singleline(&mut self.set.server)).labelled_by(label.id);
            ui.end_row();
        });
        ui.add_space(8.0);
        let ok = proto::valid_name(&self.set.name);
        if ui.add_enabled(ok, egui::Button::new(RichText::new("Go live").strong().size(16.0))).clicked() {
            self.problem = match self.set.save() {
                Ok(()) => String::new(),
                Err(e) => format!("Your settings could not be saved: {e}"),
            };
            let ctx = ui.ctx().clone();
            self.show = Some(Show::start(&self.set.server, &self.set.name, self.set.seats,
                                         self.set.avatar.clone(), move || ctx.request_repaint()));
        }
        if !ok {
            ui.weak("Names use 2-24 letters, digits, '-' or '_'.");
        }
        ui.weak("Viewers connect directly to this computer, so they can see your IP address.");
    }

    /// Returns true when the user stops the show.
    fn on_air(&self, ui: &mut egui::Ui, show: &Show) -> bool {
        match show.status() {
            Status::Live { address, seats } => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(" Live ").strong().color(Color32::WHITE).background_color(Color32::from_rgb(0xb3, 0x40, 0x1a)));
                    ui.label(format!("{} of {} seats watching", show.watching(), seats));
                });
                ui.horizontal(|ui| {
                    ui.hyperlink(&address);
                    if ui.button("Copy address").clicked() {
                        ui.ctx().copy_text(address.clone());
                    }
                });
            }
            _ => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Connecting…");
                });
            }
        }
        ui.add_space(8.0);
        ui.button("Stop").clicked()
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (mood, text, _) in MOODS {
                ui.selectable_value(&mut self.set.avatar.mood, mood, text);
            }
        });
        ui.horizontal(|ui| {
            for (text, colour) in [("Skin", &mut self.set.avatar.skin), ("Hair", &mut self.set.avatar.hair), ("Top", &mut self.set.avatar.top)] {
                ui.label(text);
                ui.color_edit_button_srgb(colour);
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label("Say");
            let field = ui.add(egui::TextEdit::singleline(&mut self.draft).char_limit(MAX_SAY_CHARS)
                .hint_text("Press Enter to show it").desired_width(220.0)).labelled_by(label.id);
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.set.avatar.say = std::mem::take(&mut self.draft).trim().to_string();
                self.talk_until = ui.input(|i| i.time) + self.set.avatar.say.chars().count() as f64 * 0.06;
                field.request_focus();
            }
            if !self.set.avatar.say.is_empty() && ui.button("Clear").clicked() {
                self.set.avatar.say.clear();
                self.talk_until = 0.0;
            }
        });
        ui.weak("Your avatar looks at the mouse. Hold Space to move its mouth.");
    }

    fn preview(&mut self, ui: &mut egui::Ui) {
        let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (mouse, now, space) = ui.input(|i| (i.pointer.latest_pos(), i.time, i.key_down(Key::Space)));
        let a = &mut self.set.avatar;
        if let Some(m) = mouse {
            // Rounded, so a still mouse sends nothing new.
            let look = |d: f32, half: f32| ((d / half).clamp(-1.0, 1.0) * 100.0).round() / 100.0;
            a.x = look(m.x - area.center().x, area.width() / 2.0);
            a.y = look(m.y - (area.top() + area.height() * 0.42), area.height() / 2.0);
        }
        if !typing {
            for (mood, _, key) in MOODS {
                if ui.input(|i| i.key_pressed(key)) {
                    a.mood = mood;
                }
            }
        }
        let talking = now < self.talk_until || (space && !typing);
        a.mouth = if talking { ((now * 13.0).sin() * (now * 5.3).cos()).abs() as f32 } else { 0.0 };
        if talking {
            ui.ctx().request_repaint_after(Duration::from_millis(33));
        }

        let p = ui.painter_at(area);
        p.rect_filled(area, 8.0, Color32::from_rgb(0xdf, 0xe9, 0xe6));
        face::draw(&p, area, a);
        if !a.say.is_empty() {
            let text = p.layout(a.say.clone(), egui::FontId::proportional(16.0), Color32::from_rgb(0x1c, 0x2b, 0x33), area.width() * 0.8);
            let bubble = egui::Align2::CENTER_BOTTOM.anchor_size(area.center_bottom() - egui::vec2(0.0, 16.0), text.size());
            p.rect_filled(bubble.expand(8.0), 10.0, Color32::WHITE);
            p.galley(bubble.min, text, Color32::BLACK);
        }
    }
}

impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(Status::Failed(why)) = self.show.as_ref().map(Show::status) {
                self.problem = why;
                self.show = None;
            }
            match self.show.take() {
                Some(show) => {
                    if !self.on_air(ui, &show) {
                        self.show = Some(show);
                    }
                }
                None => self.setup(ui),
            }
            if !self.problem.is_empty() {
                ui.colored_label(ui.visuals().error_fg_color, &self.problem);
            }
            ui.separator();
            self.controls(ui);
            ui.add_space(4.0);
            self.preview(ui);
        });
        if let Some(show) = &self.show {
            show.set_avatar(&self.set.avatar);
        }
    }
}

fn load_icon() -> Option<egui::IconData> {
    let rgba = std::fs::read(paths::icons_dir().join("icon-64.rgba")).ok()?;
    (rgba.len() == 64 * 64 * 4).then_some(egui::IconData { rgba, width: 64, height: 64 })
}

fn main() -> eframe::Result<()> {
    let wm = config::wm_class(); // "<NAME>-<label>": title, Linux app id / WM class
    let mut vp = egui::ViewportBuilder::default()
        .with_title(&wm)
        .with_app_id(&wm)
        .with_inner_size([460.0, 640.0])
        .with_min_inner_size([400.0, 480.0]);
    if let Some(icon) = load_icon() {
        vp = vp.with_icon(icon);
    }
    let app = Studio { set: Settings::load(), draft: String::new(), show: None, talk_until: 0.0, problem: String::new() };
    eframe::run_native(&wm, eframe::NativeOptions { viewport: vp, ..Default::default() },
                       Box::new(|_cc| Ok(Box::new(app))))
}
