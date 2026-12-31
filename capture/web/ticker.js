// Browsers slow down timers in covered tabs, but not in workers. The page answers each tick when
// it is done with the picture, so a slow computer skips pictures instead of falling behind.
const EVERY = 33;
let sent = 0;
const tick = () => { sent = performance.now(); postMessage(0); };
onmessage = () => setTimeout(tick, Math.max(0, EVERY - (performance.now() - sent)));
tick();
