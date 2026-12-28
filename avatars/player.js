// Draws a rig from avatars/rigs/*.json onto a canvas. app/src/player.rs does the same for the
// app's preview; RIGS.md describes the format.
export const PARAMS = ['yaw', 'pitch', 'roll', 'eyeX', 'eyeY', 'blinkL', 'blinkR', 'mouth', 'smile', 'frown', 'brow', 'wow'];
const SIZE = 1000;
const K = 0.5523;   // circle → cubic
// Hand proportions, in palm lengths: wrist to knuckle, then the three finger bones. The avatars'
// own: hosts only send directions. Thumb first.
const BONES = [[0.4, 0.38, 0.31, 0.25], [0.95, 0.46, 0.28, 0.22], [0.96, 0.5, 0.31, 0.23], [0.9, 0.46, 0.28, 0.22], [0.84, 0.36, 0.22, 0.2]];
const THICK = [0.29, 0.25, 0.255, 0.245, 0.215];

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
    this.rig = rig.hands;
    this.hand = [0, 1].map(() => ({ show: 0, goal: null, at: [0, 0], b: null }));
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

  /** `hands`: [left on screen, right on screen], each null or { at: [x, y], b: 20 × [x, y] }. */
  hands(hands) {
    hands.forEach((h, i) => { this.hand[i].goal = h; });
  }

  stepHands(dt) {
    for (const h of this.hand) {
      h.show += ((h.goal ? 1 : 0) - h.show) * (1 - Math.exp(-dt * 11));
      if (!h.goal) continue;
      if (!h.b || h.show < 0.15) { h.at = h.goal.at; h.b = h.goal.b; }   // don't glide in from an old place
      const near = 1 - Math.exp(-dt * 18);
      const ease = (a, b) => a.map((v, i) => v + (b[i] - v) * near);
      h.at = ease(h.at, h.goal.at);
      h.b = h.b.map((v, i) => ease(v, h.goal.b[i]));
    }
  }

  step(dt) {
    this.stepHands(dt);
    const near = 1 - Math.exp(-dt * 16);
    for (const k of PARAMS) this.v[k] += (this.goal[k] - this.v[k]) * near;
    this.lag += (this.v.yaw + this.v.roll - this.lag) * (1 - Math.exp(-dt * 4));
    this.t += dt;
    const t = this.t, v = this.v;
    Object.assign(v, {
      // Smiling and surprised eyes, except while shut: the shapes would add up to nonsense.
      squintL: v.smile * (1 - v.blinkL), squintR: v.smile * (1 - v.blinkR),
      openL: v.wow * (1 - v.blinkL), openR: v.wow * (1 - v.blinkR),
      handL: this.hand[0].show, handR: this.hand[1].show,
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
    ctx.globalAlpha = 1;
    this.hand.forEach((h, i) => { if (h.b && h.show > 0.02) this.drawHand(ctx, h, i); });
  }

  /** A line with round ends and corners through `points`; with `line`, an outline around it. */
  limb(ctx, points, w, fill, line) {
    ctx.beginPath();
    points.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
    if (points.length === 1) ctx.lineTo(points[0][0] + 0.01, points[0][1]);
    if (line) {
      ctx.strokeStyle = color(line, this.colors);
      ctx.lineWidth = w + this.rig.w * 2;
      ctx.stroke();
    }
    if (fill) {
      ctx.strokeStyle = color(fill, this.colors);
      ctx.lineWidth = w;
      ctx.stroke();
    }
  }

  drawHand(ctx, h, side) {
    const g = this.rig, out = side ? 1 : -1, size = g.palm;
    const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    const add = (p, d, n) => [p[0] + d[0] / 100 * n, p[1] + d[1] / 100 * n];
    // Exact near the face; further out it slows down, so that a hand never leaves the picture.
    const soft = (d, max) => {
      const near = max * 0.6, far = Math.abs(d) - near;
      return far < 0 ? d : Math.sign(d) * (near + (max - near) * (1 - Math.exp(-far / (max - near))));
    };
    const inView = (p, d, n) => [p[0] + soft(d[0] / 100 * n, 420), p[1] + soft(d[1] / 100 * n, d[1] < 0 ? p[1] - 250 : 940 - p[1])];
    const shoulder = [side ? SIZE - g.shoulder[0] : g.shoulder[0], g.shoulder[1]];
    const rest = [shoulder[0] + out * 30, g.straight ? shoulder[1] : 1300];
    const wrist = mix(rest, inView(g.face, h.at, g.unit * 3), h.show * h.show * (3 - 2 * h.show));

    // Each finger: knuckle, two joints, tip.
    const fingers = BONES.map((len, f) => {
      let p = wrist;
      return len.map((n, j) => (p = add(p, h.b[f * 4 + j], n * size)));
    });
    const knuckle = fingers.map((f) => f[0]);
    const palmTo = mix(knuckle[1], knuckle[4], 0.5);

    // Arm: straight from the body, or up from below the picture into a sleeve with a cuff.
    if (g.straight) {
      this.limb(ctx, [shoulder, wrist], g.arm, g.sleeve, g.sleeveLine);
      this.limb(ctx, [shoulder], g.arm + g.w * 2, g.sleeve);   // no seam where it meets the body
    } else {
      const elbow = [shoulder[0] * 0.65 + wrist[0] * 0.35 + out * 50, Math.max(1160, wrist[1] + 200)];
      const len = Math.hypot(elbow[0] - wrist[0], elbow[1] - wrist[1]);
      const up = (n) => mix(wrist, elbow, n / len);
      const cuff = size * 0.62, w = g.w, wide = g.arm * 1.12;
      this.limb(ctx, [up(cuff + 20), wrist], size * 0.5, g.skin, g.line);
      ctx.lineCap = 'butt';
      this.limb(ctx, [elbow, up(cuff + 30)], g.arm, g.sleeve, g.sleeveLine);
      this.limb(ctx, [up(cuff + 44 + w), up(cuff - w)], wide + w * 2, g.sleeveLine);
      this.limb(ctx, [up(cuff + 44), up(cuff)], wide, g.cuff);
      ctx.lineCap = 'round';
    }

    // Palm towards the viewer? Then bent fingers are in front of it, otherwise behind.
    const a = [knuckle[1][0] - wrist[0], knuckle[1][1] - wrist[1]], b = [knuckle[4][0] - wrist[0], knuckle[4][1] - wrist[1]];
    const front = (a[0] * b[1] - a[1] * b[0]) * out > 0;
    const palm = () => {
      const heel = mix(wrist, palmTo, 0.12);
      const ring = [heel, mix(knuckle[0], palmTo, 0.12), mix(knuckle[1], wrist, 0.12), mix(knuckle[2], wrist, 0.1), mix(knuckle[3], wrist, 0.1),
        mix(knuckle[4], wrist, 0.12), mix(heel, knuckle[4], 0.3), heel];
      const w = size * 0.3;
      this.limb(ctx, ring, w, null, g.line);
      this.limb(ctx, ring, w, g.skin);
      ctx.fillStyle = color(g.skin, this.colors);
      ctx.fill();
      if (front && !g.joint) {
        ctx.globalAlpha = 0.45;
        const c = [mix(mix(knuckle[0], knuckle[1], 0.75), wrist, 0.08), mix(palmTo, wrist, 0.5), mix(wrist, palmTo, 0.2)];
        ctx.beginPath();
        ctx.moveTo(...c[0]);
        ctx.quadraticCurveTo(...c[1], ...c[2]);
        ctx.strokeStyle = color(g.line, this.colors);
        ctx.lineWidth = g.w * 0.6;
        ctx.stroke();
        ctx.globalAlpha = 1;
      }
    };
    const base = (f) => this.limb(ctx, [mix(knuckle[f], wrist, 0.3), mix(knuckle[f], fingers[f][1], front ? 0 : 0.2)], size * THICK[f], g.skin);
    const finger = (f) => {
      const w = size * THICK[f], p = fingers[f];
      this.limb(ctx, p, w, null, g.line);
      if (front) base(f);
      this.limb(ctx, p, w, g.skin);
      if (g.joint) for (const j of [1, 2]) this.limb(ctx, [p[j]], w * 0.45, g.joint);
      if (g.nail && !front) this.limb(ctx, [mix(p[3], p[2], 0.25), mix(p[3], p[2], -0.05)], w * 0.5, g.nail);
    };
    if (front) palm();
    for (const f of [4, 3, 2, 1, 0]) finger(f);
    if (!front) {
      palm();
      for (const f of [4, 3, 2, 1, 0]) base(f);
    }
    if (g.joint) this.limb(ctx, [wrist], size * 0.3, g.joint, g.line);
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
