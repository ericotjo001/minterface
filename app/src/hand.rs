//! Draws arms and hands on top of an avatar. avatars/player.js (`drawHand`) does the same:
//! change both together.
use crate::player::{color, SIZE};
use proto::{Hand, Look};
use serde::Deserialize;
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Shader, Stroke, Transform};

type P = [f32; 2];

/// Hand proportions, in palm lengths: wrist to knuckle, then the three finger bones. The avatars'
/// own: hosts only send directions. Thumb first.
const BONES: [[f32; 4]; 5] = [[0.4, 0.38, 0.31, 0.25], [0.95, 0.46, 0.28, 0.22], [0.96, 0.5, 0.31, 0.23], [0.9, 0.46, 0.28, 0.22],
                              [0.84, 0.36, 0.22, 0.2]];
const THICK: [f32; 5] = [0.29, 0.25, 0.255, 0.245, 0.215];

/// "hands" in a rig, see avatars/RIGS.md.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Rig {
    face: P,
    unit: f32,
    shoulder: P,
    palm: f32,
    arm: f32,
    sleeve: String,
    sleeve_line: String,
    cuff: Option<String>,
    skin: String,
    line: String,
    w: f32,
    nail: Option<String>,
    joint: Option<String>,
    #[serde(default)]
    straight: bool,
}

#[cfg(test)]
impl Rig {
    pub fn colors(&self) -> impl Iterator<Item = &String> {
        assert!(self.straight || self.cuff.is_some(), "a sleeve needs a cuff");
        [&self.sleeve, &self.sleeve_line, &self.skin, &self.line].into_iter().chain(&self.cuff).chain(&self.nail).chain(&self.joint)
    }
}

/// One arm on its way to where it should be.
#[derive(Default)]
pub struct Arm {
    /// 0 = down and out of sight, 1 = up.
    pub show: f32,
    at: P,
    bones: Option<[P; 20]>,
}

fn mix(a: P, b: P, t: f32) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn add(p: P, d: P, n: f32) -> P {
    [p[0] + d[0] / 100.0 * n, p[1] + d[1] / 100.0 * n]
}

/// Exact near the face; further out it slows down, so that a hand never leaves the picture.
fn in_view(p: P, d: P, n: f32) -> P {
    let soft = |d: f32, max: f32| {
        let near = max * 0.6;
        let far = d.abs() - near;
        if far < 0.0 { d } else { d.signum() * (near + (max - near) * (1.0 - (-far / (max - near)).exp())) }
    };
    [p[0] + soft(d[0] / 100.0 * n, 420.0), p[1] + soft(d[1] / 100.0 * n, if d[1] < 0.0 { p[1] - 250.0 } else { 940.0 - p[1] })]
}

/// Where and in what to draw.
struct Pen<'a> {
    pix: &'a mut Pixmap,
    ts: Transform,
    look: &'a Look,
    /// Outline width.
    w: f32,
    cap: LineCap,
}

impl Pen<'_> {
    fn paint(&self, c: &str) -> Option<Paint<'static>> {
        Some(Paint { shader: Shader::SolidColor(color(c, self.look)?), anti_alias: true, ..Default::default() })
    }

    fn stroke(&mut self, points: &[P], w: f32, c: &str) {
        let mut b = PathBuilder::new();
        for (i, p) in points.iter().enumerate() {
            if i == 0 { b.move_to(p[0], p[1]) } else { b.line_to(p[0], p[1]) }
        }
        if let [p] = points {
            b.line_to(p[0] + 0.01, p[1]);
        }
        if let (Some(path), Some(paint)) = (b.finish(), self.paint(c)) {
            let s = Stroke { width: w, line_cap: self.cap, line_join: LineJoin::Round, ..Default::default() };
            self.pix.stroke_path(&path, &paint, &s, self.ts, None);
        }
    }

    fn outline(&mut self, points: &[P], w: f32, c: &str) {
        self.stroke(points, w + self.w * 2.0, c);
    }

    fn limb(&mut self, points: &[P], w: f32, fill: &str, line: &str) {
        self.outline(points, w, line);
        self.stroke(points, w, fill);
    }
}

impl Arm {
    pub fn step(&mut self, goal: Option<&Hand>, dt: f32) {
        self.show += (goal.is_some() as u8 as f32 - self.show) * (1.0 - (-dt * 11.0).exp());
        let Some(goal) = goal else { return };
        let (at, to) = (goal.at.map(f32::from), goal.b.map(|b| b.map(f32::from)));
        let near = 1.0 - (-dt * 18.0).exp();
        match &mut self.bones {
            Some(bones) if self.show >= 0.15 => {
                self.at = mix(self.at, at, near);
                bones.iter_mut().zip(to).for_each(|(b, to)| *b = mix(*b, to, near));
            }
            // Don't glide in from an old place.
            _ => {
                self.at = at;
                self.bones = Some(to);
            }
        }
    }

    pub fn draw(&self, pix: &mut Pixmap, ts: Transform, g: &Rig, right: bool, look: &Look) {
        let Some(bones) = self.bones.filter(|_| self.show > 0.02) else { return };
        let mut pen = Pen { pix, ts, look, w: g.w, cap: LineCap::Round };
        let out = if right { 1.0 } else { -1.0 };
        let size = g.palm;
        let shoulder = [if right { SIZE - g.shoulder[0] } else { g.shoulder[0] }, g.shoulder[1]];
        let rest = [shoulder[0] + out * 30.0, if g.straight { shoulder[1] } else { 1300.0 }];
        let wrist = mix(rest, in_view(g.face, self.at, g.unit * 3.0), self.show * self.show * (3.0 - 2.0 * self.show));

        // Each finger: knuckle, two joints, tip.
        let fingers: [[P; 4]; 5] = std::array::from_fn(|f| {
            let mut p = wrist;
            std::array::from_fn(|j| {
                p = add(p, bones[f * 4 + j], BONES[f][j] * size);
                p
            })
        });
        let knuckle = fingers.map(|f| f[0]);
        let palm_to = mix(knuckle[1], knuckle[4], 0.5);

        // Arm: straight from the body, or up from below the picture into a sleeve with a cuff.
        if g.straight {
            pen.limb(&[shoulder, wrist], g.arm, &g.sleeve, &g.sleeve_line);
            pen.outline(&[shoulder], g.arm, &g.sleeve); // no seam where it meets the body
        } else {
            let elbow = [shoulder[0] * 0.65 + wrist[0] * 0.35 + out * 50.0, (wrist[1] + 200.0).max(1160.0)];
            let len = (elbow[0] - wrist[0]).hypot(elbow[1] - wrist[1]);
            let up = |n: f32| mix(wrist, elbow, n / len);
            let (cuff, wide) = (size * 0.62, g.arm * 1.12);
            pen.limb(&[up(cuff + 20.0), wrist], size * 0.5, &g.skin, &g.line);
            pen.cap = LineCap::Butt;
            pen.limb(&[elbow, up(cuff + 30.0)], g.arm, &g.sleeve, &g.sleeve_line);
            pen.outline(&[up(cuff + 44.0 + g.w), up(cuff - g.w)], wide, &g.sleeve_line);
            pen.stroke(&[up(cuff + 44.0), up(cuff)], wide, g.cuff.as_ref().unwrap_or(&g.sleeve));
            pen.cap = LineCap::Round;
        }

        // Palm towards the viewer? Then bent fingers are in front of it, otherwise behind.
        let (a, b) = ([knuckle[1][0] - wrist[0], knuckle[1][1] - wrist[1]], [knuckle[4][0] - wrist[0], knuckle[4][1] - wrist[1]]);
        let front = (a[0] * b[1] - a[1] * b[0]) * out > 0.0;
        let base = |pen: &mut Pen, f: usize| {
            pen.stroke(&[mix(knuckle[f], wrist, 0.3), mix(knuckle[f], fingers[f][1], if front { 0.0 } else { 0.2 })], size * THICK[f], &g.skin)
        };
        let palm = |pen: &mut Pen| {
            let heel = mix(wrist, palm_to, 0.12);
            let ring = [heel, mix(knuckle[0], palm_to, 0.12), mix(knuckle[1], wrist, 0.12), mix(knuckle[2], wrist, 0.1),
                        mix(knuckle[3], wrist, 0.1), mix(knuckle[4], wrist, 0.12), mix(heel, knuckle[4], 0.3), heel];
            pen.limb(&ring, size * 0.3, &g.skin, &g.line);
            let mut b = PathBuilder::new();
            b.move_to(ring[0][0], ring[0][1]);
            ring[1..].iter().for_each(|p| b.line_to(p[0], p[1]));
            if let (Some(path), Some(paint)) = (b.finish(), pen.paint(&g.skin)) {
                pen.pix.fill_path(&path, &paint, FillRule::Winding, pen.ts, None);
            }
            if front && g.joint.is_none() {
                let c = [mix(mix(knuckle[0], knuckle[1], 0.75), wrist, 0.08), mix(palm_to, wrist, 0.5), mix(wrist, palm_to, 0.2)];
                let mut b = PathBuilder::new();
                b.move_to(c[0][0], c[0][1]);
                b.quad_to(c[1][0], c[1][1], c[2][0], c[2][1]);
                if let (Some(path), Some(mut tone)) = (b.finish(), color(&g.line, pen.look)) {
                    tone.apply_opacity(0.45);
                    let paint = Paint { shader: Shader::SolidColor(tone), anti_alias: true, ..Default::default() };
                    let s = Stroke { width: g.w * 0.6, line_cap: LineCap::Round, ..Default::default() };
                    pen.pix.stroke_path(&path, &paint, &s, pen.ts, None);
                }
            }
        };
        let finger = |pen: &mut Pen, f: usize| {
            let (w, p) = (size * THICK[f], &fingers[f]);
            pen.outline(p, w, &g.line);
            if front {
                base(pen, f);
            }
            pen.stroke(p, w, &g.skin);
            if let Some(c) = &g.joint {
                pen.stroke(&p[1..2], w * 0.45, c);
                pen.stroke(&p[2..3], w * 0.45, c);
            }
            if let Some(c) = g.nail.as_ref().filter(|_| !front) {
                pen.stroke(&[mix(p[3], p[2], 0.25), mix(p[3], p[2], -0.05)], w * 0.5, c);
            }
        };
        if front {
            palm(&mut pen);
        }
        (0..5).rev().for_each(|f| finger(&mut pen, f));
        if !front {
            palm(&mut pen);
            (0..5).rev().for_each(|f| base(&mut pen, f));
        }
        if let Some(c) = &g.joint {
            pen.limb(&[wrist], size * 0.3, c, &g.line);
        }
    }
}
