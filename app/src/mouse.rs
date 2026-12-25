//! Moving the avatar without a camera: it looks at the mouse, keys 1-4 set the mood, Space talks.
use eframe::egui::{self, Key};
use proto::Pose;

#[derive(Clone, Copy, PartialEq, Default)]
enum Mood {
    Calm,
    #[default]
    Happy,
    Surprised,
    Sad,
}

const MOODS: [(Mood, &str, Key); 4] = [
    (Mood::Calm, "1 Calm", Key::Num1),
    (Mood::Happy, "2 Happy", Key::Num2),
    (Mood::Surprised, "3 Surprised", Key::Num3),
    (Mood::Sad, "4 Sad", Key::Num4),
];

#[derive(Default)]
pub struct Mouse {
    mood: Mood,
    /// egui time until which the mouth moves.
    talk_until: f64,
}

impl Mouse {
    /// Moves the mouth for about as long as it takes to say `text`.
    pub fn talk(&mut self, now: f64, text: &str) {
        self.talk_until = now + text.chars().count() as f64 * 0.06;
    }

    pub fn moods(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (mood, text, _) in MOODS {
                ui.selectable_value(&mut self.mood, mood, text);
            }
        });
    }

    pub fn pose(&mut self, ui: &egui::Ui, area: egui::Rect) -> Pose {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (at, now, space) = ui.input(|i| (i.pointer.latest_pos(), i.time, i.key_down(Key::Space)));
        if !typing {
            for (mood, _, key) in MOODS {
                if ui.input(|i| i.key_pressed(key)) {
                    self.mood = mood;
                }
            }
        }
        let look = |d: f32, half: f32| (d / half).clamp(-1.0, 1.0) * 100.0;
        let (x, y) = at.map_or((0.0, 0.0), |m| (look(m.x - area.center().x, area.width() / 2.0),
                                                look(m.y - (area.top() + area.height() * 0.5), area.height() / 2.0)));
        // Uneven gaps, so it doesn't look like clockwork.
        let blink = if (now % 3.7) < 0.13 || (now % 5.9) < 0.13 { 100 } else { 0 };
        let mouth = if now < self.talk_until || (space && !typing) {
            ((now * 13.0).sin() * (now * 5.3).cos()).abs() * 100.0
        } else {
            0.0
        };
        let (smile, frown, brow, wow) = match self.mood {
            Mood::Calm => (0, 0, 0, 0),
            Mood::Happy => (45, 0, 10, 0),
            Mood::Surprised => (0, 0, 70, 90),
            Mood::Sad => (0, 90, 0, 0),
        };
        [(x * 0.8) as i8, (y * 0.7) as i8, (x * 0.25) as i8, x as i8, y as i8, blink, blink, mouth as i8, smile, frown, brow, wow]
    }
}
