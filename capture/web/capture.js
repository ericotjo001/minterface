// Turns the camera picture into a few whole numbers and sends only those (see capture/src/lib.rs).
// The picture is never put on the page either, in case the host shares their screen.
import { FaceLandmarker, HandLandmarker } from './vision_bundle.mjs';

const $ = (id) => document.getElementById(id);
const say = (t) => { if ($('status').textContent !== t) $('status').textContent = t; };
const video = document.createElement('video');
video.muted = video.playsInline = true;

let faces = null, handsIn = null;   // the two detectors
let stream = null;
let straight = null;   // the host's relaxed face; measured from there
let samples = [];
let cameras = [];
let current = 0;

const ws = new WebSocket(location.href.replace(/^http/, 'ws') + 'ws');
ws.onclose = () => {
  stop();
  for (const id of ['start', 'center', 'next']) $(id).hidden = true;
  say('The camera is off. You can close this page.');
};

function stop() {
  stream?.getTracks().forEach((t) => t.stop());
  stream = video.srcObject = null;
}

async function start() {
  if (!navigator.mediaDevices) return say('This browser can\'t use the camera here. Open this address in Chrome, Edge or Firefox.');
  $('start').disabled = true;
  try {
    say('Starting…');
    const wasm = { wasmLoaderPath: './vision_wasm_internal.js', wasmBinaryPath: './vision_wasm_internal.wasm' };
    handsIn ??= await HandLandmarker.createFromOptions(wasm,
      { baseOptions: { modelAssetPath: './hand_landmarker.task', delegate: 'CPU' }, runningMode: 'VIDEO', numHands: 2 });
    faces ??= await FaceLandmarker.createFromOptions(wasm,
      { baseOptions: { modelAssetPath: './face_landmarker.task', delegate: 'CPU' }, runningMode: 'VIDEO', numFaces: 1,
        outputFaceBlendshapes: true, outputFacialTransformationMatrixes: true });
    stop();
    const id = cameras[current]?.deviceId;
    const got = await navigator.mediaDevices.getUserMedia({
      audio: false, video: { width: 640, height: 480, frameRate: 30, ...(id && { deviceId: { exact: id } }) } });
    if (ws.readyState !== WebSocket.OPEN) return got.getTracks().forEach((t) => t.stop());
    stream = video.srcObject = got;
    await video.play();
    cameras = (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === 'videoinput');
    current = Math.max(0, cameras.findIndex((c) => c.deviceId === got.getVideoTracks()[0].getSettings().deviceId));
    recenter();
    $('start').hidden = true;
    $('center').hidden = false;
    $('next').hidden = cameras.length < 2;
  } catch (e) {
    console.warn(e);
    say(e.name === 'NotAllowedError' ? 'The browser blocked the camera. Allow it for this page, then try again.'
      : e.name === 'NotFoundError' ? 'No camera found. Plug one in, then try again.'
      : e.name === 'NotReadableError' ? 'Another program is using the camera. Close it, then try again.'
      : 'The camera could not start. Reload this page to try again.');
    $('start').hidden = false;
  } finally {
    $('start').disabled = false;
  }
}

function recenter() { straight = null; samples = []; }

// The avatar mirrors the host: their left is left on screen. The camera sees them the other way
// round, so its x axis is flipped here.
function measure(result) {
  const m = result.facialTransformationMatrixes[0].data;   // 4×4 by columns, y up, z to the camera
  const s = Object.fromEntries(result.faceBlendshapes[0].categories.map((c) => [c.categoryName, c.score]));
  const both = (k) => (s[`${k}Left`] + s[`${k}Right`]) / 2;
  return {
    yaw: -Math.asin(m[8]), pitch: -Math.asin(m[9]), roll: -Math.atan2(m[4], m[5]),
    eyeX: (s.eyeLookOutRight + s.eyeLookInLeft - s.eyeLookOutLeft - s.eyeLookInRight) / 2,
    eyeY: both('eyeLookDown') - both('eyeLookUp'),
    blinkL: s.eyeBlinkLeft, blinkR: s.eyeBlinkRight,
    mouth: s.jawOpen, smile: both('mouthSmile'), frown: Math.max(both('mouthFrown'), both('browDown')),
    brow: (s.browInnerUp + both('browOuterUp')) / 2 - both('browDown'), wow: both('eyeWide'),
  };
}

function pose(f) {
  const d = (k) => f[k] - straight[k];
  // An expression rises from the relaxed face (plus a little slack) to its full strength.
  const up = (k, slack, full) => (d(k) - slack) / full;
  let blinkL = up('blinkL', 0.12, 0.35), blinkR = up('blinkR', 0.12, 0.35);
  // Glasses and side light make eyes close unevenly; only a clear difference is a wink.
  if (Math.abs(blinkL - blinkR) < 0.5) blinkL = blinkR = (blinkL + blinkR) / 2;
  const pos = (v) => Math.min(1, Math.max(0, v));
  const any = (v) => Math.min(1, Math.max(-1, v));
  return [any(d('yaw') / 0.55), any(d('pitch') / 0.4), any(d('roll') / 0.5), any(d('eyeX') / 0.5), any(d('eyeY') / 0.5),
    pos(blinkL), pos(blinkR), pos(up('mouth', 0.03, 0.45)), pos(up('smile', 0.08, 0.6)), pos(up('frown', 0.1, 0.4)),
    any(d('brow') / 0.5), pos(up('wow', 0.05, 0.35))].map((v) => Math.round(v * 100));
}

// Hands are placed relative to the face, so touching a cheek looks like touching a cheek.
let face = null;
function findFace(points, w, h) {
  const [a, b, top, chin] = [234, 454, 10, 152].map((i) => [points[i].x * w, points[i].y * h]);
  const width = Math.max(Math.hypot(b[0] - a[0], b[1] - a[1]), 0.75 * Math.hypot(chin[0] - top[0], chin[1] - top[1]));
  const now = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, width];
  face = face ? face.map((v, i) => v + (now[i] - v) * 0.2) : now;   // steady, or the hands would shake along
}

const HOLD = 400;   // ms to keep a hand that is lost for a moment
let kept = [null, null], keptAt = [0, 0];
let turn = 0, slow = false;

function measureHands(result, w, h, now) {
  const [cx, cy, width] = face ?? [w / 2, h * 0.42, w * 0.22];
  const percent = (v) => Math.round(Math.min(1, Math.max(-1, v)) * 100);
  const found = result.landmarks.map((points, n) => {
    const world = result.worldLandmarks[n];
    // Directions only: dividing by the length removes the real proportions of the hand.
    const bones = [...Array(20).keys()].map((i) => {
      const a = world[i % 4 ? i : 0], b = world[i + 1];
      const d = [b.x - a.x, b.y - a.y, b.z - a.z], len = Math.hypot(...d) || 1;
      return [percent(-d[0] / len), percent(d[1] / len)];
    });
    const at = [percent(-(points[0].x * w - cx) / width / 3), percent((points[0].y * h - cy) / width / 3)];
    return { side: result.handedness[n][0].categoryName === 'Left' ? 0 : 1, hand: { at, b: bones } };
  });
  if (found.length === 2 && found[0].side === found[1].side) {
    found.sort((a, b) => a.hand.at[0] - b.hand.at[0]).forEach((f, i) => { f.side = i; });
  }
  for (const f of found) { kept[f.side] = f.hand; keptAt[f.side] = now; }
  kept = kept.map((k, i) => (now - keptAt[i] < HOLD ? k : null));
}

const send = (p, h) => ws.send(JSON.stringify({ p, h }));

function tick() {
  if (!stream || ws.readyState !== WebSocket.OPEN || video.readyState < 2) return;
  if (stream.getVideoTracks()[0].readyState === 'ended') {
    stop();
    $('start').hidden = false;
    return say('The camera was disconnected.');
  }
  const now = performance.now(), w = video.videoWidth, h = video.videoHeight;
  const result = faces.detectForVideo(video, now);
  if (result.faceLandmarks.length) findFace(result.faceLandmarks[0], w, h);
  // Finding hands is the slow part: where it takes long, do it every other time so the face stays smooth.
  if (!slow || ++turn % 2) {
    const start = performance.now();
    measureHands(handsIn.detectForVideo(video, now), w, h, now);
    slow = performance.now() - start > 20;
  }
  const hands = kept;
  if (!result.faceBlendshapes.length) {
    say(hands.some(Boolean) ? 'Following your hands. No face in view.' : 'No face in view. Your avatar is resting.');
    return send(null, hands);
  }
  const f = measure(result);
  if (!straight) {
    say('Look straight ahead with a relaxed face…');
    samples.push(f);
    if (samples.length < 20) return send(null, hands);
    straight = Object.fromEntries(Object.keys(f).map((k) => [k, samples.map((x) => x[k]).sort((a, b) => a - b)[10]]));
  }
  say('Your avatar is following you.');
  send(pose(f), hands);
}

const ticker = new Worker('./ticker.js');
ticker.onmessage = () => { try { tick(); } finally { ticker.postMessage(0); } };
$('start').onclick = start;
$('center').onclick = recenter;
$('next').onclick = () => { current = (current + 1) % cameras.length; start(); };
