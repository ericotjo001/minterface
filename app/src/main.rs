// No console window on Windows for a GUI app (remove this line if appinfo::CONSOLE).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! The host's window: choose an avatar, go live, move it with the camera or mouse and keyboard.
mod mouse;
mod player;
mod settings;

use appinfo::{config, paths};
use capture::{Capture, Tracking, NEUTRAL};
use eframe::egui::{self, Color32, Key, RichText, Sense};
use host::{Show, Status};
use mouse::Mouse;
use player::Player;
use proto::{Character, Look, Pose, MAX_SAY_CHARS};
use settings::Settings;
use std::time::Duration;
use tokio::sync::watch;

struct Studio {
    set: Settings,
    draft: String,
    problem: String,
    show: Option<Show>,
    /// None = mouse and keyboard.
    camera: Option<Capture>,
    mouse: Mouse,
    player: Player,
    preview: Option<egui::TextureHandle>,
    /// What viewers see. The camera writes `pose` directly, so it works while this window is hidden.
    look: watch::Sender<Look>,
    pose: watch::Sender<Pose>,
}

impl Studio {
    fn new() -> Studio {
        let set = Settings::load();
        let player = Player::new(set.character);
        let look = Look { character: set.character, colors: set.colors.unwrap_or(player.default_colors), say: String::new() };
        Studio { set, draft: String::new(), problem: String::new(), show: None, camera: None, mouse: Mouse::default(), player,
                 preview: None, look: watch::Sender::new(look), pose: watch::Sender::new(NEUTRAL) }
    }

    fn setup(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("setup").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            let label = ui.label("Stage name");
            ui.add(egui::TextEdit::singleline(&mut self.set.name).char_limit(24).hint_text("not your real name")).labelled_by(label.id);
            self.set.name.make_ascii_lowercase();
            ui.end_row();
            let label = ui.label("Private words");
            ui.add(egui::TextEdit::singleline(&mut self.set.private).password(true).hint_text("real name, town, school, …"))
                .labelled_by(label.id)
                .on_hover_text("Separate them with commas. They stay on this computer, and Minterface refuses to show them to viewers.");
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
            self.go_live(ui.ctx());
        }
        if !ok {
            ui.weak("Stage names use 2-24 letters, digits, '-' or '_'.");
        }
    }

    fn go_live(&mut self, ctx: &egui::Context) {
        if let Some(what) = proto::private::find(&self.set.name, &self.set.private_words()) {
            self.problem = format!("Choose another stage name: this one looks like it has {what} in it.");
            return;
        }
        if proto::private::shows_ip(&self.set.server) {
            self.problem = "Use a server with a name, such as https://example.com. Viewers would see this IP address, \
                            and if the server is at your home, it is yours.".into();
            return;
        }
        self.set.colors = Some(self.look.borrow().colors);
        self.problem = match self.set.save() {
            Ok(()) => String::new(),
            Err(e) => format!("Your settings could not be saved: {e}"),
        };
        let ctx = ctx.clone();
        self.show = Some(Show::start(&self.set.server, &self.set.name, self.set.seats, self.look.subscribe(),
                                     self.pose.subscribe(), move || ctx.request_repaint()));
    }

    /// Returns true when the user stops the show.
    fn on_air(&self, ui: &mut egui::Ui, show: &Show) -> bool {
        match show.status() {
            Status::Live { address, seats, watching } => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(" Live ").strong().color(Color32::WHITE).background_color(Color32::from_rgb(0xb3, 0x40, 0x1a)));
                    ui.label(format!("{watching} of {seats} seats watching"));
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

    fn avatar(&mut self, ui: &mut egui::Ui) {
        let mut look = self.look.borrow().clone();
        ui.horizontal(|ui| {
            ui.label("Avatar");
            for c in Character::ALL {
                let name = c.id()[..1].to_uppercase() + &c.id()[1..];
                if ui.selectable_label(look.character == c, name).clicked() && look.character != c {
                    self.player = Player::new(c);
                    self.set.character = c;
                    look.character = c;
                    look.colors = self.player.default_colors;
                }
            }
        });
        ui.horizontal(|ui| {
            for (text, color) in self.player.color_labels.iter().zip(&mut look.colors) {
                ui.color_edit_button_srgb(color);
                ui.label(text);
            }
            if look.colors != self.player.default_colors && ui.small_button("Reset").clicked() {
                look.colors = self.player.default_colors;
            }
        });
        ui.horizontal(|ui| {
            let label = ui.label("Say");
            let field = ui.add(egui::TextEdit::singleline(&mut self.draft).char_limit(MAX_SAY_CHARS)
                .hint_text("Press Enter to show it").desired_width(240.0)).labelled_by(label.id);
            if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                field.request_focus();
                match proto::private::find(&self.draft, &self.set.private_words()) {
                    Some(what) => self.problem = format!("Not shown to anyone: that looks like it has {what} in it."),
                    None => {
                        self.problem.clear();
                        look.say = std::mem::take(&mut self.draft).trim().to_string();
                        self.mouse.talk(ui.input(|i| i.time), &look.say);
                    }
                }
            }
            if !look.say.is_empty() && ui.button("Clear").clicked() {
                look.say.clear();
            }
        });
        self.look.send_if_modified(|l| {
            let differs = *l != look;
            *l = look;
            differs
        });
    }

    fn motion(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Move with");
            if ui.selectable_label(self.camera.is_none(), "Mouse and keys").clicked() {
                self.camera = None;
            }
            if ui.selectable_label(self.camera.is_some(), "Camera").clicked() && self.camera.is_none() {
                let ctx = ui.ctx().clone();
                match Capture::start(paths::resources_dir().join("face-tracking"), self.pose.clone(), move || ctx.request_repaint()) {
                    Ok(c) => {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(c.url()));
                        self.problem.clear();
                        self.camera = Some(c);
                    }
                    Err(e) => self.problem = e,
                }
            }
        });
        let Some(cam) = &self.camera else {
            self.mouse.moods(ui);
            ui.weak("It looks at the mouse. Hold Space to talk.");
            return;
        };
        ui.horizontal(|ui| {
            ui.label(match cam.tracking() {
                Tracking::Waiting => "Press Start camera on the page in your browser.",
                Tracking::NoFace => "No face in view. The avatar is resting.",
                Tracking::Following => "Following your face.",
            });
            if cam.tracking() == Tracking::Waiting && ui.button("Open the page again").clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(cam.url()));
            }
        });
        ui.weak("The camera picture never leaves that page. Viewers only get the avatar.");
    }

    fn stage(&mut self, ui: &mut egui::Ui) {
        let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        if self.camera.is_none() {
            let pose = self.mouse.pose(ui, area);
            self.pose.send_if_modified(|p| {
                let differs = *p != pose;
                *p = pose;
                differs
            });
        }
        let p = ui.painter_at(area);
        p.rect_filled(area, 8.0, Color32::from_rgb(0xdf, 0xe9, 0xe6));
        let look = self.look.borrow().clone();
        self.player.step(*self.pose.borrow(), ui.input(|i| i.stable_dt).min(0.1));
        let side = area.width().min(area.height());
        let pixels = (side * ui.ctx().pixels_per_point()).clamp(1.0, 900.0) as u32;
        if let Some(pix) = self.player.draw(pixels, &look) {
            let image = egui::ColorImage::from_rgba_premultiplied([pixels as usize; 2], pix.data());
            let texture = self.preview.get_or_insert_with(|| ui.ctx().load_texture("avatar", egui::ColorImage::default(), Default::default()));
            texture.set(image, Default::default());
            let place = egui::Align2::CENTER_BOTTOM.anchor_size(area.center_bottom(), egui::vec2(side, side));
            p.image(texture.id(), place, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        if !look.say.is_empty() {
            let text = p.layout(look.say, egui::FontId::proportional(16.0), Color32::from_rgb(0x1c, 0x2b, 0x33), area.width() * 0.8);
            let bubble = egui::Align2::CENTER_BOTTOM.anchor_size(area.center_bottom() - egui::vec2(0.0, 16.0), text.size());
            p.rect_filled(bubble.expand(8.0), 10.0, Color32::WHITE);
            p.galley(bubble.min, text, Color32::BLACK);
        }
        ui.ctx().request_repaint_after(Duration::from_millis(33));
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
            self.avatar(ui);
            ui.separator();
            self.motion(ui);
            ui.add_space(4.0);
            self.stage(ui);
        });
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
        .with_inner_size([480.0, 780.0])
        .with_min_inner_size([440.0, 560.0]);
    if let Some(icon) = load_icon() {
        vp = vp.with_icon(icon);
    }
    eframe::run_native(&wm, eframe::NativeOptions { viewport: vp, ..Default::default() },
                       Box::new(|_cc| Ok(Box::new(Studio::new()))))
}
