// Draws a rig from avatars/rigs/*.json onto a canvas. app/src/player.rs does the same for the
// app's preview; RIGS.md describes the format.
export const PARAMS = ['yaw', 'pitch', 'roll', 'eyeX', 'eyeY', 'blinkL', 'blinkR', 'mouth', 'smile', 'frown', 'brow', 'wow'];
const SIZE = 1000;
const K = 0.5523;   // circle → cubic

function parsePath(d) {
  const cmds = [], nums = [];
  for (const t of d.trim().split(/\s+/)) /[A-Z]/.test(t) ? cmds.push(t) : nums.push(Number(t));
  return { cmds, nums };
}

function ellipse([x, y, rx, ry]) {
  const a = rx * K, b = ry * K;
  return { cmds: ['M', 'C', 'C', 'C', 'C', 'Z'], nums: [x + rx, y,
    x + rx, y + b, x + a, y + ry, x, y + ry, x - a, y + ry, x - rx, y + b, x - rx, y,
    x - rx, y - b, x - a, y - ry, x, y - ry, x + a, y - ry, x + rx, y - b, x + rx, y] };
}

const flipName = (k) => k.replace(/([LR])$/, (s) => (s === 'L' ? 'R' : 'L'));
const flipKeys = (o, f = (v) => v) => o && Object.fromEntries(Object.entries(o).map(([k, v]) => [flipName(k), f(v)]));

function flipPath(p) {
  return { cmds: p.cmds, nums: p.nums.map((v, i) => (i % 2 ? v : SIZE - v)) };
}
function flipPaint(f) {
  if (!f || typeof f === 'string') return f;
  const g = { ...f };
  if (g.lin) g.lin = [SIZE - g.lin[0], g.lin[1], SIZE - g.lin[2], g.lin[3]];
  if (g.rad) g.rad = [SIZE - g.rad[0], g.rad[1], g.rad[2]];
  return g;
}

// The copy a "mirror" part gets on the other side. Moves stay as they are: the head turns one way.
function flip(p) {
  return {
    ...p,
    path: p.path && flipPath(p.path),
    to: flipKeys(p.to, flipPath),
    fill: flipPaint(p.fill), stroke: flipPaint(p.stroke),
    rot: flipKeys(p.rot), move: flipKeys(p.move), alpha: flipKeys(p.alpha), scale: flipKeys(p.scale),
    flipRot: !p.flipRot,
    at: p.at && [SIZE - p.at[0], p.at[1]],
    clip: p.clip && flip(p.clip),
    parts: p.parts?.map(flip),
  };
}

function load(p) {
  const out = { ...p };
  if (p.d) out.path = parsePath(p.d);
  if (p.e) out.path = ellipse(p.e);
  if (p.to) out.to = Object.fromEntries(Object.entries(p.to).map(([k, d]) => [k, parsePath(d)]));
  for (const k in out.to) {
    if (`${out.to[k].cmds}` !== `${out.path.cmds}`) throw new Error(`"${k}" has another structure than ${p.d}`);
  }
  if (p.clip) out.clip = load(p.clip);
  if (p.parts) out.parts = loadAll(p.parts);
  return out;
}
function loadAll(parts) {
  return parts.flatMap((p) => {
    const one = load(p);
    return p.mirror ? [one, flip(one)] : [one];
  });
}

const DARK = [36, 18, 48];
function color(c, colors) {
  const [paint, at] = c.split('@');
  const [name, mix] = paint.split(':');
  let rgb, alpha = Number(at ?? 1);
  if (name[0] === '$') rgb = colors[name.slice(1)];
  else {
    rgb = [1, 3, 5].map((i) => parseInt(name.slice(i, i + 2), 16));
    if (name.length === 9) alpha = parseInt(name.slice(7), 16) / 255;
  }
  const m = Number(mix ?? 0);
  if (m) rgb = rgb.map((v, i) => Math.round(v + ((m < 0 ? DARK[i] : 255) - v) * Math.abs(m)));
  return `rgba(${rgb},${alpha})`;
}

export class Player {
  /** `rig`: parsed JSON of avatars/rigs/<character>.json */
  constructor(rig, colors) {
    this.parts = loadAll(rig.parts);
    this.colors = colors;
    this.v = Object.fromEntries(PARAMS.map((k) => [k, 0]));
    this.goal = { ...this.v };
    this.lag = 0;
    this.t = 0;
  }

  /** `pose`: whole numbers -100..100 in PARAMS order. */
  pose(pose) {
    PARAMS.forEach((k, i) => { this.goal[k] = pose[i] / 100; });
  }

  step(dt) {
    const near = 1 - Math.exp(-dt * 16);
    for (const k of PARAMS) this.v[k] += (this.goal[k] - this.v[k]) * near;
    this.lag += (this.v.yaw + this.v.roll - this.lag) * (1 - Math.exp(-dt * 4));
    this.t += dt;
    const t = this.t, v = this.v;
    Object.assign(v, {
      // Smiling and surprised eyes, except while shut: the shapes would add up to nonsense.
      squintL: v.smile * (1 - v.blinkL), squintR: v.smile * (1 - v.blinkR),
      openL: v.wow * (1 - v.blinkL), openR: v.wow * (1 - v.blinkR),
      swing: this.lag - v.yaw - v.roll,
      breath: Math.sin(t * 1.7),
      sway: Math.sin(t * 1.1),
      twitch: t % 4.3 < 0.35 ? Math.abs(Math.sin(t * 18)) : 0,
    });
  }

  /** Fits the 1000×1000 drawing into the canvas, standing on its bottom edge. */
  draw(ctx, w, h) {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
    const s = Math.min(w, h) / SIZE;
    ctx.setTransform(s, 0, 0, s, (w - s * SIZE) / 2, h - s * SIZE);
    ctx.lineCap = ctx.lineJoin = 'round';
    for (const p of this.parts) this.part(ctx, p, 1);
  }

  sum(map, base = 0) {
    for (const k in map) base += map[k] * this.v[k];
    return base;
  }

  trace(p) {
    let n = p.path.nums;
    for (const k in p.to) {
      const v = this.v[k], to = p.to[k].nums;
      if (v) n = n.map((x, i) => x + (to[i] - p.path.nums[i]) * v);
    }
    const out = new Path2D();
    let i = 0;
    for (const c of p.path.cmds) {
      if (c === 'M') out.moveTo(n[i++], n[i++]);
      else if (c === 'L') out.lineTo(n[i++], n[i++]);
      else if (c === 'Q') out.quadraticCurveTo(n[i++], n[i++], n[i++], n[i++]);
      else if (c === 'C') out.bezierCurveTo(n[i++], n[i++], n[i++], n[i++], n[i++], n[i++]);
      else out.closePath();
    }
    return out;
  }

  paint(ctx, f) {
    if (typeof f === 'string') return color(f, this.colors);
    const g = f.lin ? ctx.createLinearGradient(...f.lin) : ctx.createRadialGradient(f.rad[0], f.rad[1], 0, ...f.rad);
    for (const [at, c] of f.stops) g.addColorStop(at, color(c, this.colors));
    return g;
  }

  part(ctx, p, alpha) {
    alpha *= Math.min(1, Math.max(0, this.sum(p.alpha, p.a ?? 1)));
    if (alpha <= 0) return;
    ctx.save();
    if (p.move || p.rot || p.scale) {
      let dx = 0, dy = 0, sx = 1, sy = 1;
      for (const k in p.move) { dx += p.move[k][0] * this.v[k]; dy += p.move[k][1] * this.v[k]; }
      for (const k in p.scale) { sx += p.scale[k][0] * this.v[k]; sy += p.scale[k][1] * this.v[k]; }
      const [x, y] = p.at ?? [0, 0];
      ctx.translate(x + dx, y + dy);
      if (p.rot) ctx.rotate(this.turn(p) * Math.PI / 180);
      ctx.scale(sx, sy);
      ctx.translate(-x, -y);
    }
    if (p.clip) ctx.clip(this.trace(p.clip));
    if (p.path) {
      const path = this.trace(p);
      ctx.globalAlpha = alpha;
      if (p.fill) { ctx.fillStyle = this.paint(ctx, p.fill); ctx.fill(path); }
      if (p.stroke) { ctx.strokeStyle = this.paint(ctx, p.stroke); ctx.lineWidth = p.w; ctx.stroke(path); }
    }
    for (const c of p.parts ?? []) this.part(ctx, c, alpha);
    ctx.restore();
  }

  // On a mirrored copy, own expressions turn the other way, but whole-body motion doesn't.
  turn(p) {
    let deg = 0;
    for (const k in p.rot) deg += p.rot[k] * this.v[k] * (p.flipRot && k !== 'swing' && k !== 'roll' ? -1 : 1);
    return deg;
  }
}
