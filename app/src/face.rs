//! Draws the avatar preview. Same shapes as the viewer page (server/web/avatar.js):
//! change both together. Units: head radius = 1, origin = resting head centre, y down.
use eframe::egui::epaint::QuadraticBezierShape;
use eframe::egui::{pos2, vec2, Color32, Painter, Rect, Shape, Stroke};
use std::f32::consts::TAU;
use proto::{Avatar, Mood};

const INK: Color32 = Color32::from_rgb(0x2a, 0x20, 0x24);

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn draw(p: &Painter, area: Rect, a: &Avatar) {
    let r = area.width().min(area.height()) * 0.24;
    let origin = pos2(area.center().x, area.top() + area.height() * 0.42);
    let at = |x: f32, y: f32| origin + vec2(x, y) * r;
    let ellipse = |x: f32, y: f32, rx: f32, ry: f32, fill: Color32| {
        // Not egui's EllipseShape: its outline is visibly jagged at this size.
        let points = (0..96).map(|i| (i as f32 / 96.0 * TAU).sin_cos())
            .map(|(sin, cos)| at(x + rx * cos, y + ry * sin)).collect();
        p.add(Shape::convex_polygon(points, fill, Stroke::NONE));
    };
    let (hx, hy) = (a.x * 0.12, a.y * 0.08); // the head leans
    let (fx, fy) = (hx + a.x * 0.16, hy + a.y * 0.12); // the face turns further

    ellipse(0.0, 2.35, 1.35, 1.25, rgb(a.top));
    ellipse(hx * 0.5, 1.05, 0.32, 0.4, rgb(a.skin));
    ellipse(hx, hy - 0.12, 1.1, 1.1, rgb(a.hair));
    ellipse(fx * 0.6, hy + 0.1, 0.9, 0.92, rgb(a.skin));

    let surprised = a.mood == Mood::Surprised;
    let open = if surprised { 1.25 } else { 1.0 };
    for s in [-1.0, 1.0] {
        ellipse(fx + s * 0.34, fy, 0.17, 0.19 * open, Color32::WHITE);
        ellipse(fx + s * 0.34 + a.x * 0.07, fy + a.y * 0.07, 0.085, 0.095, INK);
    }

    let curve = |x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32| {
        p.add(QuadraticBezierShape::from_points_stroke(
            [at(x0, y0), at(cx, cy), at(x1, y1)], false, Color32::TRANSPARENT, Stroke::new(0.06 * r, INK)));
    };
    let lift = if surprised { 0.12 } else { 0.0 };
    let inner = if a.mood == Mood::Sad { -0.1 } else { 0.0 };
    for s in [-1.0, 1.0] {
        curve(fx + s * 0.2, fy - 0.3 - lift + inner, fx + s * 0.34, fy - 0.38 - lift, fx + s * 0.5, fy - 0.3 - lift);
    }
    let my = fy + 0.5;
    if a.mouth > 0.05 || surprised {
        let least = if surprised { 0.12 } else { 0.0 };
        ellipse(fx, my, 0.17, (0.04 + a.mouth * 0.17).max(least), Color32::from_rgb(0x7a, 0x27, 0x33));
    } else {
        let bend = match a.mood {
            Mood::Happy => 0.2,
            Mood::Sad => -0.2,
            _ => 0.0,
        };
        curve(fx - 0.25, my - bend / 4.0, fx, my + bend, fx + 0.25, my - bend / 4.0);
    }
}
