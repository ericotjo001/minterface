// Turns the camera picture into 12 numbers and sends only those (see capture/src/lib.rs).
// The picture is never put on the page either, in case the host shares their screen.
import { FaceLandmarker } from './vision_bundle.mjs';

const $ = (id) => document.getElementById(id);
const say = (t) => { if ($('status').textContent !== t) $('status').textContent = t; };
const video = document.createElement('video');
video.muted = video.playsInline = true;

let landmarker = null;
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
    landmarker ??= await FaceLandmarker.createFromOptions(
      { wasmLoaderPath: './vision_wasm_internal.js', wasmBinaryPath: './vision_wasm_internal.wasm' },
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

function tick() {
  if (!stream || ws.readyState !== WebSocket.OPEN || video.readyState < 2) return;
  if (stream.getVideoTracks()[0].readyState === 'ended') {
    stop();
    $('start').hidden = false;
    return say('The camera was disconnected.');
  }
  const result = landmarker.detectForVideo(video, performance.now());
  if (!result.faceBlendshapes.length) {
    say('No face in view. Your avatar is resting.');
    return ws.send('null');
  }
  const f = measure(result);
  if (!straight) {
    say('Look straight ahead with a relaxed face…');
    samples.push(f);
    if (samples.length < 20) return ws.send('null');
    straight = Object.fromEntries(Object.keys(f).map((k) => [k, samples.map((x) => x[k]).sort((a, b) => a - b)[10]]));
  }
  say('Your avatar is following you.');
  ws.send(JSON.stringify(pose(f)));
}

new Worker('./ticker.js').onmessage = tick;
$('start').onclick = start;
$('center').onclick = recenter;
$('next').onclick = () => { current = (current + 1) % cameras.length; start(); };
