// Draws the avatar. Same shapes as the host's preview (app/src/face.rs): change both together.
// Units: head radius = 1, origin = resting head centre, y down.
const rgb = ([r, g, b]) => `rgb(${r} ${g} ${b})`;

export function draw(ctx, w, h, a, blink) {
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.clearRect(0, 0, w, h);
  const r = Math.min(w, h) * 0.24;
  ctx.setTransform(r, 0, 0, r, w / 2, h * 0.42);
  const ellipse = (x, y, rx, ry, fill) => {
    ctx.beginPath();
    ctx.ellipse(x, y, rx, ry, 0, 0, Math.PI * 2);
    ctx.fillStyle = fill;
    ctx.fill();
  };
  const hx = a.x * 0.12, hy = a.y * 0.08;   // the head leans
  const fx = hx + a.x * 0.16, fy = hy + a.y * 0.12;  // the face turns further
  const ink = '#2a2024';

  ellipse(0, 2.35, 1.35, 1.25, rgb(a.top));
  ellipse(hx * 0.5, 1.05, 0.32, 0.4, rgb(a.skin));
  ellipse(hx, hy - 0.12, 1.1, 1.1, rgb(a.hair));
  ellipse(fx * 0.6, hy + 0.1, 0.9, 0.92, rgb(a.skin));

  const open = blink ? 0.08 : a.mood === 'surprised' ? 1.25 : 1;
  for (const s of [-1, 1]) {
    ellipse(fx + s * 0.34, fy, 0.17, 0.19 * open, '#fff');
    if (!blink) ellipse(fx + s * 0.34 + a.x * 0.07, fy + a.y * 0.07, 0.085, 0.095, ink);
  }

  ctx.strokeStyle = ink;
  ctx.lineWidth = 0.06;
  ctx.lineCap = 'round';
  const curve = (x0, y0, cx, cy, x1, y1) => {
    ctx.beginPath();
    ctx.moveTo(x0, y0);
    ctx.quadraticCurveTo(cx, cy, x1, y1);
    ctx.stroke();
  };
  const lift = a.mood === 'surprised' ? 0.12 : 0;
  const inner = a.mood === 'sad' ? -0.1 : 0;
  for (const s of [-1, 1]) {
    curve(fx + s * 0.2, fy - 0.3 - lift + inner, fx + s * 0.34, fy - 0.38 - lift, fx + s * 0.5, fy - 0.3 - lift);
  }
  const my = fy + 0.5;
  if (a.mouth > 0.05 || a.mood === 'surprised') {
    ellipse(fx, my, 0.17, Math.max(0.04 + a.mouth * 0.17, a.mood === 'surprised' ? 0.12 : 0), '#7a2733');
  } else {
    const bend = { calm: 0, happy: 0.2, sad: -0.2 }[a.mood] ?? 0;
    curve(fx - 0.25, my - bend / 4, fx, my + bend, fx + 0.25, my - bend / 4);
  }
}
