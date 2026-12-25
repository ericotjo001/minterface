// The viewer page: take a seat, get introduced to the host, then receive the avatar directly.
import { draw } from '/avatar.js';

const $ = (id) => document.getElementById(id);
const name = decodeURIComponent(location.pathname.split('/')[2]);
const CONNECT_WITHIN = 20000;
const REFUSED = {
  offline: `${name} isn't live right now.`,
  full: 'Every seat is taken. Try again when someone leaves.',
};

let target = null;   // latest avatar from the host
let shown = null;    // what is drawn, easing towards target
let leave = null;    // ends the current connection
let blinkAt = performance.now() + 2500;

$('name').textContent = name;
document.title = `${name} on Minterface`;
$('status').textContent = `Watch ${name}`;

function idle(message) {
  leave?.();
  leave = null;
  target = shown = null;
  $('live').hidden = $('say').hidden = true;
  $('panel').hidden = $('join').hidden = $('note').hidden = false;
  $('join').textContent = 'Try again';
  $('status').textContent = message;
}

function join() {
  $('join').hidden = true;
  $('status').textContent = 'Connecting…';
  const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
  let pc = null;
  let over = false;
  let queue = Promise.resolve();   // handle signals one at a time, in order
  const end = (message) => { if (!over) idle(message); };
  const noRoute = `Couldn't connect directly to ${name}. A different network, such as Wi-Fi instead of mobile data, may work.`;
  const timer = setTimeout(() => end(noRoute), CONNECT_WITHIN);
  leave = () => { over = true; clearTimeout(timer); pc?.close(); ws.close(); };

  const signal = (data) => { if (ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ t: 'signal', data })); };

  function seat(ice) {
    pc = new RTCPeerConnection({ iceServers: ice });
    pc.onicecandidate = (e) => { if (e.candidate) signal({ candidate: e.candidate.toJSON() }); };
    pc.onconnectionstatechange = () => { if (pc.connectionState === 'failed') end(noRoute); };
    pc.ondatachannel = ({ channel }) => {
      channel.onmessage = (e) => {
        if (over) return;
        if (!target) {
          clearTimeout(timer);
          $('panel').hidden = true;
          $('live').hidden = false;
        }
        target = JSON.parse(e.data);
        $('say').hidden = !target.say;
        if ($('say').textContent !== target.say) $('say').textContent = target.say;
      };
      channel.onclose = () => end('The show has ended.');
    };
  }

  async function onSignal(data) {
    if (data.candidate) return pc.addIceCandidate(data.candidate);
    await pc.setRemoteDescription(data.sdp);
    const answer = await pc.createAnswer();
    signal({ sdp: answer });       // before setLocalDescription, so it precedes our candidates
    await pc.setLocalDescription(answer);
  }

  ws.onopen = () => ws.send(JSON.stringify({ t: 'view', name }));
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.t === 'seat') seat(m.ice);
    else if (m.t === 'signal') queue = queue.then(() => onSignal(m.data)).catch((err) => { if (!over) console.warn(err); });
    else if (m.t === 'ended') end('The show has ended.');
    else if (m.t === 'error') end(REFUSED[m.code] ?? 'That address isn\'t valid.');
  };
  ws.onclose = () => end("Lost the connection to Minterface.");
}

function frame(now) {
  const c = $('stage');
  const w = Math.round(c.clientWidth * devicePixelRatio), h = Math.round(c.clientHeight * devicePixelRatio);
  if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
  const ctx = c.getContext('2d');
  if (target) {
    const from = shown ?? target;
    const ease = (k) => from[k] + (target[k] - from[k]) * 0.3;
    shown = { ...target, x: ease('x'), y: ease('y'), mouth: ease('mouth') };
    if (now > blinkAt + 130) blinkAt = now + 2000 + Math.random() * 3000;
    draw(ctx, w, h, shown, now > blinkAt);
  } else {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, w, h);
  }
  requestAnimationFrame(frame);
}

$('join').onclick = join;
requestAnimationFrame(frame);
