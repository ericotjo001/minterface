//! Draws a rig from avatars/rigs/*.json for the preview. avatars/player.js does the same for
//! browsers; avatars/RIGS.md describes the format.
use crate::hand::{Arm, Rig as HandRig};
use proto::{Character, Look, Motion, COLORS, PARAMS};
use serde::Deserialize;
use std::collections::BTreeMap;
use tiny_skia::{Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path, PathBuilder, Pixmap,
                Point, RadialGradient, Shader, SpreadMode, Stroke, Transform};

pub const SIZE: f32 = 1000.0;
type Map<T> = BTreeMap<String, T>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rig {
    #[serde(rename = "label")]
    _label: String,
    colors: Map<(String, String)>,
    hands: HandRig,
    parts: Vec<Part>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(deny_unknown_fields, default)]
struct Part {
    #[serde(rename = "note")]
    _note: String,
    d: Option<Outline>,
    e: Option<[f32; 4]>,
    to: Map<Outline>,
    fill: Option<Fill>,
    stroke: Option<Fill>,
    w: f32,
    a: Option<f32>,
    alpha: Map<f32>,
    #[serde(rename = "move")]
    shift: Map<[f32; 2]>,
    rot: Map<f32>,
    scale: Map<[f32; 2]>,
    at: [f32; 2],
    clip: Option<Box<Part>>,
    parts: Vec<Part>,
    mirror: bool,
    #[serde(skip)]
    flipped: bool,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum Fill {
    Flat(String),
    Lin { lin: [f32; 4], stops: Vec<(f32, String)> },
    Rad { rad: [f32; 3], stops: Vec<(f32, String)> },
}

#[derive(Deserialize, Clone)]
#[serde(try_from = "String")]
struct Outline {
    cmds: Vec<char>,
    nums: Vec<f32>,
}

fn arity(c: char) -> Option<usize> {
    Some(match c {
        'M' | 'L' => 2,
        'Q' => 4,
        'C' => 6,
        'Z' => 0,
        _ => return None,
    })
}

impl TryFrom<String> for Outline {
    type Error = String;
    fn try_from(d: String) -> Result<Self, String> {
        let (mut cmds, mut nums) = (Vec::new(), Vec::new());
        let mut need = 0;
        for t in d.split_whitespace() {
            if let Ok(n) = t.parse::<f32>() {
                nums.push(n);
            } else {
                let c = t.chars().next().filter(|_| t.len() == 1).ok_or(format!("{t:?} in path"))?;
                if nums.len() != need {
                    return Err(format!("wrong count of numbers before {c} in {d:?}"));
                }
                need += arity(c).ok_or(format!("{c:?} in path"))?;
                cmds.push(c);
            }
        }
        if nums.len() != need {
            return Err(format!("wrong count of numbers at the end of {d:?}"));
        }
        Ok(Outline { cmds, nums })
    }
}

impl Outline {
    fn ellipse([x, y, rx, ry]: [f32; 4]) -> Outline {
        let (a, b) = (rx * 0.5523, ry * 0.5523);
        Outline {
            cmds: vec!['M', 'C', 'C', 'C', 'C', 'Z'],
            nums: vec![x + rx, y, x + rx, y + b, x + a, y + ry, x, y + ry, x - a, y + ry, x - rx, y + b, x - rx, y,
                       x - rx, y - b, x - a, y - ry, x, y - ry, x + a, y - ry, x + rx, y - b, x + rx, y],
        }
    }

    fn flip(&mut self) {
        self.nums.iter_mut().step_by(2).for_each(|x| *x = SIZE - *x);
    }
}

fn flip_name(k: &str) -> String {
    match (k.strip_suffix('L'), k.strip_suffix('R')) {
        (Some(s), _) => format!("{s}R"),
        (_, Some(s)) => format!("{s}L"),
        _ => k.into(),
    }
}

fn flip_keys<T: Clone>(m: &mut Map<T>) {
    *m = m.iter().map(|(k, v)| (flip_name(k), v.clone())).collect();
}

impl Part {
    /// Resolves ellipses and "mirror" copies.
    fn load(mut self) -> Vec<Part> {
        if let Some(e) = self.e.take() {
            self.d = Some(Outline::ellipse(e));
        }
        self.clip = self.clip.map(|c| Box::new(c.load().remove(0)));
        self.parts = self.parts.into_iter().flat_map(Part::load).collect();
        if self.mirror {
            let mut copy = self.clone();
            copy.flip();
            vec![self, copy]
        } else {
            vec![self]
        }
    }

    /// Moves stay as they are: the head turns one way.
    fn flip(&mut self) {
        self.d.iter_mut().chain(self.to.values_mut()).for_each(Outline::flip);
        flip_keys(&mut self.to);
        flip_keys(&mut self.alpha);
        flip_keys(&mut self.shift);
        flip_keys(&mut self.rot);
        flip_keys(&mut self.scale);
        for f in self.fill.iter_mut().chain(self.stroke.iter_mut()) {
            match f {
                Fill::Flat(_) => {}
                Fill::Lin { lin, .. } => {
                    lin[0] = SIZE - lin[0];
                    lin[2] = SIZE - lin[2];
                }
                Fill::Rad { rad, .. } => rad[0] = SIZE - rad[0],
            }
        }
        self.at[0] = SIZE - self.at[0];
        self.flipped = !self.flipped;
        self.clip.iter_mut().for_each(|c| c.flip());
        self.parts.iter_mut().for_each(Part::flip);
    }
}

/// `#rrggbb` → bytes.
fn hex(s: &str) -> Option<[u8; 3]> {
    let n = u32::from_str_radix(s.strip_prefix('#')?.get(..6)?, 16).ok()?;
    Some([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

pub struct Player {
    /// In the order of `COLORS`.
    pub color_labels: [String; 4],
    pub default_colors: [[u8; 3]; 4],
    parts: Vec<Part>,
    hand_rig: HandRig,
    arms: [Arm; 2],
    v: Map<f32>,
    lag: f32,
    t: f32,
}

impl Player {
    pub fn new(character: Character) -> Player {
        Self::parse(character).expect("rigs are checked by the tests")
    }

    fn parse(character: Character) -> Result<Player, String> {
        let rig: Rig = serde_json::from_str(avatars::rig(character)).map_err(|e| e.to_string())?;
        let color = |k: &str| rig.colors.get(k).ok_or(format!("no colour {k}"));
        let mut color_labels = <[String; 4]>::default();
        let mut default_colors = [[0; 3]; 4];
        for (i, k) in COLORS.iter().enumerate() {
            let (label, value) = color(k)?;
            color_labels[i] = label.clone();
            default_colors[i] = hex(value).ok_or(format!("colour {value}"))?;
        }
        let mut p = Player { color_labels, default_colors, hand_rig: rig.hands, arms: Default::default(),
                             parts: rig.parts.into_iter().flat_map(Part::load).collect(), v: Map::new(), lag: 0.0, t: 0.0 };
        p.step(&Motion::default(), 0.0);
        Ok(p)
    }

    pub fn step(&mut self, goal: &Motion, dt: f32) {
        for (arm, h) in self.arms.iter_mut().zip(&goal.h) {
            arm.step(h.as_ref(), dt);
        }
        let near = 1.0 - (-dt * 16.0).exp();
        for (k, g) in PARAMS.iter().zip(goal.p) {
            let v = self.v.entry(k.to_string()).or_default();
            *v += (g as f32 / 100.0 - *v) * near;
        }
        let get = |k: &str| self.v[k];
        let turn = get("yaw") + get("roll");
        self.lag += (turn - self.lag) * (1.0 - (-dt * 4.0).exp());
        self.t += dt;
        let t = self.t;
        let extra = [
            ("squintL", get("smile") * (1.0 - get("blinkL"))),
            ("squintR", get("smile") * (1.0 - get("blinkR"))),
            ("openL", get("wow") * (1.0 - get("blinkL"))),
            ("openR", get("wow") * (1.0 - get("blinkR"))),
            ("handL", self.arms[0].show),
            ("handR", self.arms[1].show),
            ("swing", self.lag - turn),
            ("breath", (t * 1.7).sin()),
            ("sway", (t * 1.1).sin()),
            ("twitch", if t % 4.3 < 0.35 { (t * 18.0).sin().abs() } else { 0.0 }),
        ];
        self.v.extend(extra.map(|(k, v)| (k.to_string(), v)));
    }

    /// A `side`×`side` picture with a transparent background.
    pub fn draw(&self, side: u32, look: &Look) -> Option<Pixmap> {
        let mut pix = Pixmap::new(side, side)?;
        let s = side as f32 / SIZE;
        for p in &self.parts {
            self.part(&mut pix, p, 1.0, Transform::from_scale(s, s), None, look);
        }
        for (side, arm) in self.arms.iter().enumerate() {
            arm.draw(&mut pix, Transform::from_scale(s, s), &self.hand_rig, side == 1, look);
        }
        Some(pix)
    }

    fn sum(&self, map: &Map<f32>) -> f32 {
        map.iter().map(|(k, f)| f * self.v[k]).sum()
    }

    fn sum2(&self, map: &Map<[f32; 2]>) -> (f32, f32) {
        map.iter().fold((0.0, 0.0), |(x, y), (k, f)| (x + f[0] * self.v[k], y + f[1] * self.v[k]))
    }

    fn part(&self, pix: &mut Pixmap, p: &Part, alpha: f32, mut ts: Transform, mask: Option<&Mask>, look: &Look) {
        let alpha = alpha * (p.a.unwrap_or(1.0) + self.sum(&p.alpha)).clamp(0.0, 1.0);
        if alpha <= 0.0 {
            return;
        }
        if !(p.shift.is_empty() && p.rot.is_empty() && p.scale.is_empty()) {
            let (dx, dy) = self.sum2(&p.shift);
            let (sx, sy) = self.sum2(&p.scale);
            // On a mirrored copy, own expressions turn the other way, but whole-body motion doesn't.
            let turn: f32 = p.rot.iter()
                .map(|(k, f)| f * self.v[k] * if p.flipped && k != "swing" && k != "roll" { -1.0 } else { 1.0 }).sum();
            let [x, y] = p.at;
            ts = ts.pre_translate(x + dx, y + dy).pre_concat(Transform::from_rotate(turn))
                .pre_scale(1.0 + sx, 1.0 + sy).pre_translate(-x, -y);
        }
        let mut cut = None;
        if let Some(outline) = p.clip.as_ref().and_then(|c| self.trace(c)) {
            let m = match mask {
                Some(old) => {
                    let mut m = old.clone();
                    m.intersect_path(&outline, FillRule::Winding, true, ts);
                    Some(m)
                }
                None => Mask::new(pix.width(), pix.height()).map(|mut m| {
                    m.fill_path(&outline, FillRule::Winding, true, ts);
                    m
                }),
            };
            cut = m;
        }
        let mask = cut.as_ref().or(mask);
        if let Some(outline) = self.trace(p) {
            if let Some(paint) = p.fill.as_ref().and_then(|f| paint(f, alpha, look)) {
                pix.fill_path(&outline, &paint, FillRule::Winding, ts, mask);
            }
            if let Some(paint) = p.stroke.as_ref().and_then(|f| paint(f, alpha, look)) {
                let stroke = Stroke { width: p.w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
                pix.stroke_path(&outline, &paint, &stroke, ts, mask);
            }
        }
        for c in &p.parts {
            self.part(pix, c, alpha, ts, mask, look);
        }
    }

    fn trace(&self, p: &Part) -> Option<Path> {
        let base = p.d.as_ref()?;
        let mut n = base.nums.clone();
        for (k, to) in &p.to {
            let v = self.v[k];
            if v != 0.0 {
                n.iter_mut().zip(to.nums.iter().zip(&base.nums)).for_each(|(x, (to, from))| *x += (to - from) * v);
            }
        }
        let mut b = PathBuilder::new();
        let mut i = 0;
        for &c in &base.cmds {
            let a = &n[i..];
            match c {
                'M' => b.move_to(a[0], a[1]),
                'L' => b.line_to(a[0], a[1]),
                'Q' => b.quad_to(a[0], a[1], a[2], a[3]),
                'C' => b.cubic_to(a[0], a[1], a[2], a[3], a[4], a[5]),
                _ => b.close(),
            }
            i += arity(c).unwrap_or(0);
        }
        b.finish()
    }
}

const DARK: [f32; 3] = [36.0, 18.0, 48.0];

pub fn color(c: &str, look: &Look) -> Option<Color> {
    let (paint, at) = c.split_once('@').map_or((c, None), |(p, a)| (p, Some(a)));
    let (name, mix) = paint.split_once(':').map_or((paint, None), |(n, m)| (n, Some(m)));
    let mut alpha: f32 = at.map_or(Some(1.0), |a| a.parse().ok())?;
    let rgb = if let Some(k) = name.strip_prefix('$') {
        look.colors[COLORS.iter().position(|c| *c == k)?]
    } else {
        if name.len() == 9 {
            alpha = u8::from_str_radix(&name[7..], 16).ok()? as f32 / 255.0;
        }
        hex(name)?
    };
    let m: f32 = mix.map_or(Some(0.0), |m| m.parse().ok())?;
    let ch = |i: usize| {
        let v = rgb[i] as f32;
        ((v + (if m < 0.0 { DARK[i] } else { 255.0 } - v) * m.abs()) / 255.0).clamp(0.0, 1.0)
    };
    Color::from_rgba(ch(0), ch(1), ch(2), alpha)
}

fn paint(f: &Fill, alpha: f32, look: &Look) -> Option<Paint<'static>> {
    let tone = |c: &str| {
        let mut c = color(c, look)?;
        c.apply_opacity(alpha);
        Some(c)
    };
    let stops = |s: &[(f32, String)]| s.iter().map(|(at, c)| Some(GradientStop::new(*at, tone(c)?))).collect::<Option<Vec<_>>>();
    let shader = match f {
        Fill::Flat(c) => Shader::SolidColor(tone(c)?),
        Fill::Lin { lin, stops: s } => LinearGradient::new(Point::from_xy(lin[0], lin[1]), Point::from_xy(lin[2], lin[3]),
                                                           stops(s)?, SpreadMode::Pad, Transform::identity())?,
        Fill::Rad { rad, stops: s } => {
            let c = Point::from_xy(rad[0], rad[1]);
            RadialGradient::new(c, c, rad[2], stops(s)?, SpreadMode::Pad, Transform::identity())?
        }
    };
    Some(Paint { shader, anti_alias: true, ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(p: &Part, known: &Map<f32>, look: &Look) {
        let names = p.to.keys().chain(p.alpha.keys()).chain(p.shift.keys()).chain(p.rot.keys()).chain(p.scale.keys());
        names.for_each(|k| assert!(known.contains_key(k), "unknown parameter {k}"));
        for (k, to) in &p.to {
            assert_eq!(p.d.as_ref().map(|d| &d.cmds), Some(&to.cmds), "{k} has another structure ({})", p._note);
        }
        for f in p.fill.iter().chain(&p.stroke) {
            assert!(paint(f, 1.0, look).is_some(), "bad colour in {}", p._note);
        }
        assert!(p.stroke.is_none() || p.w > 0.0, "stroke without w in {}", p._note);
        p.clip.iter().for_each(|c| check(c, known, look));
        p.parts.iter().for_each(|c| check(c, known, look));
    }

    #[test]
    fn rigs_are_sound_and_drawable() {
        for c in Character::ALL {
            let mut p = Player::parse(c).unwrap_or_else(|e| panic!("{c:?}: {e}"));
            let look = Look { character: c, colors: p.default_colors, say: String::new() };
            p.parts.iter().for_each(|x| check(x, &p.v, &look));
            for c in p.hand_rig.colors() {
                assert!(color(c, &look).is_some(), "bad colour {c}");
            }
            let count = |p: &Player| p.draw(200, &look).unwrap().pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(count(&p) > 5000, "{c:?} is nearly empty");
            for pose in [[100; 12], [-100, -100, -100, -100, -100, 100, 0, 100, 0, 100, -100, 0]] {
                p.step(&Motion { p: pose, ..Default::default() }, 5.0);
                assert!(count(&p) > 5000, "{c:?} falls apart at {pose:?}");
            }
        }
    }
}
