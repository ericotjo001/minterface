//! Moving the avatar without a camera: it looks at the mouse, keys 1-4 set the mood, 5-8 raise
//! the hands, Space talks.
use eframe::egui::{self, Key};
use proto::{Hand, Hands, Motion};
use std::collections::BTreeMap;
use std::sync::LazyLock;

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

#[derive(Clone, Copy, PartialEq)]
enum Gesture {
    Wave,
    Peace,
    Point,
    Cheer,
}

const GESTURES: [(Gesture, &str, Key); 4] = [
    (Gesture::Wave, "5 Wave", Key::Num5),
    (Gesture::Peace, "6 Peace", Key::Num6),
    (Gesture::Point, "7 Point", Key::Num7),
    (Gesture::Cheer, "8 Cheer", Key::Num8),
];

static BONES: LazyLock<BTreeMap<String, [[i8; 2]; 20]>> =
    LazyLock::new(|| serde_json::from_str(avatars::GESTURES).expect("checked by the tests"));

impl Gesture {
    fn hands(self, now: f64) -> Hands {
        let now = now as f32;
        let hand = |name: &str, x: f32, y: f32, turn: f32| {
            let (sin, cos) = turn.sin_cos();
            let b = BONES[name].map(|[x, y]| {
                let (x, y) = (x as f32, y as f32);
                [(x * cos - y * sin) as i8, (x * sin + y * cos) as i8]
            });
            Hand { at: [x as i8, y as i8], b }
        };
        let other = |h: Hand| Hand { at: [-h.at[0], h.at[1]], b: h.b.map(|[x, y]| [-x, y]) };
        match self {
            Gesture::Wave => [Some(hand("wave", -33.0 + (now * 7.0).sin() * 3.0, 9.0, (now * 7.0).sin() * 0.35)), None],
            Gesture::Peace => [Some(hand("peace", -31.0, 10.0, (now * 2.0).sin() * 0.08)), None],
            Gesture::Point => [Some(hand("point", -31.0, 10.0, (now * 5.0).sin() * 0.12)), None],
            Gesture::Cheer => {
                let h = |t: f32| hand("cheer", -32.0, 13.0 + (now * 9.0 + t).sin() * 6.0, 0.0);
                [Some(h(0.0)), Some(other(h(1.6)))]
            }
        }
    }
}

#[derive(Default)]
pub struct Mouse {
    mood: Mood,
    gesture: Option<Gesture>,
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
        ui.horizontal(|ui| {
            for (gesture, text, _) in GESTURES {
                if ui.selectable_label(self.gesture == Some(gesture), text).clicked() {
                    self.toggle(gesture);
                }
            }
        });
    }

    fn toggle(&mut self, g: Gesture) {
        self.gesture = if self.gesture == Some(g) { None } else { Some(g) };
    }

    pub fn motion(&mut self, ui: &egui::Ui, area: egui::Rect) -> Motion {
        let typing = ui.ctx().egui_wants_keyboard_input();
        let (at, now, space) = ui.input(|i| (i.pointer.latest_pos(), i.time, i.key_down(Key::Space)));
        if !typing {
            for (mood, _, key) in MOODS {
                if ui.input(|i| i.key_pressed(key)) {
                    self.mood = mood;
                }
            }
            for (gesture, _, key) in GESTURES {
                if ui.input(|i| i.key_pressed(key)) {
                    self.toggle(gesture);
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
        let p = [(x * 0.8) as i8, (y * 0.7) as i8, (x * 0.25) as i8, x as i8, y as i8, blink, blink, mouth as i8, smile, frown, brow, wow];
        Motion { p, h: self.gesture.map(|g| g.hands(now)).unwrap_or_default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gestures_exist() {
        for (g, ..) in GESTURES {
            assert!(g.hands(1.0)[0].is_some());
        }
    }
}
