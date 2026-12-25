// Browsers slow down timers in covered tabs, but not in workers.
setInterval(() => postMessage(0), 33);
