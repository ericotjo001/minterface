// The viewer page: take a seat, then draw what the server passes on from the host.
import { Player } from '/player.js';

const $ = (id) => document.getElementById(id);
const name = decodeURIComponent(location.pathname.split('/')[2]);
const COLORS = ['skin', 'hair', 'eyes', 'top'];
const REFUSED = {
  offline: `${name} isn't live right now.`,
  full: 'Every seat is taken. Try again when someone leaves.',
};

let player = null;
let character = null;
let pose = null;
let hands = [null, null];
let leave = null;   // ends the current connection

$('name').textContent = name;
document.title = `${name} on Minterface`;
$('status').textContent = `Watch ${name}`;

function idle(message) {
  leave?.();
  leave = player = character = pose = null;
  hands = [null, null];
  $('live').hidden = $('say').hidden = true;
  $('panel').hidden = $('join').hidden = $('note').hidden = false;
  $('join').textContent = 'Try again';
  $('status').textContent = message;
}

function join() {
  $('join').hidden = true;
  $('status').textContent = 'Connecting…';
  const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
  let over = false;
  const end = (message) => { if (!over) idle(message); };
  leave = () => { over = true; ws.close(); };

  async function onLook(look) {
    const colors = Object.fromEntries(COLORS.map((k, i) => [k, look.colors[i]]));
    if (character !== look.character) {
      character = look.character;
      const rig = await (await fetch(`/avatars/${look.character}`)).json();
      if (over || character !== look.character) return;   // changed again meanwhile
      player = new Player(rig, colors);
      if (pose) player.pose(pose);
      player.hands(hands);
    }
    if (player) player.colors = colors;
    $('panel').hidden = true;
    $('live').hidden = false;
    $('say').hidden = !look.say;
    if ($('say').textContent !== look.say) $('say').textContent = look.say;
  }

  ws.onopen = () => ws.send(JSON.stringify({ t: 'view', name }));
  ws.onmessage = (e) => {
    if (over) return;
    const m = JSON.parse(e.data);
    if (m.t === 'pose') { pose = m.p; player?.pose(pose); }
    else if (m.t === 'hands') { hands = m.h; player?.hands(hands); }
    else if (m.t === 'look') onLook(m).catch(() => end("Couldn't load the avatar."));
    else if (m.t === 'ended') end('The show has ended.');
    else if (m.t === 'error') end(REFUSED[m.code] ?? "That address isn't valid.");
  };
  ws.onclose = () => end('Lost the connection to Minterface.');
}

let last = 0;
function frame(now) {
  const c = $('stage');
  const w = Math.round(c.clientWidth * devicePixelRatio), h = Math.round(c.clientHeight * devicePixelRatio);
  if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
  const ctx = c.getContext('2d');
  if (player) {
    player.step(Math.min(0.1, (now - last) / 1000));
    player.draw(ctx, w, h);
  } else {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
  }
  last = now;
  requestAnimationFrame(frame);
}

$('join').onclick = join;
requestAnimationFrame(frame);
