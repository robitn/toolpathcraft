// Time-based toolpath playback. The cursor advances by elapsed time along the path, so it glides
// along each G-code block instead of jumping to its end. `store.play.pos` is a fractional block index.
import { computed } from 'vue';
import { store, selectedOp, selectedPath } from './state.js';

const RAPID_MM_MIN = 6000;   // mockup rapid rate

// Duration in seconds of the move that ends at each point (index 0 has none).
export const cumTimes = computed(() => {
  const pts = selectedPath.value;
  const p = selectedOp.value?.params ?? {};
  const out = [0];
  for (let i = 1; i < pts.length; i++) {
    const a = pts[i - 1];
    const b = pts[i];
    const len = Math.hypot(b.x - a.x, b.y - a.y, b.z - a.z);
    const zOnly = Math.hypot(b.x - a.x, b.y - a.y) < 1e-9;
    const feed = b.rapid ? RAPID_MM_MIN : (zOnly ? p.feedZ : (p.feedXY ?? p.feedZ)) || 600;
    out.push(out[i - 1] + Math.max(len / (feed / 60), 1e-4));
  }
  return out;
});
export const totalTime = computed(() => cumTimes.value[cumTimes.value.length - 1] ?? 0);
export const lastIndex = computed(() => Math.max(0, selectedPath.value.length - 1));

function timeAt(idx) {
  const c = cumTimes.value;
  const i = Math.min(Math.max(0, idx), c.length - 1);
  const k = Math.floor(i);
  const nxt = c[Math.min(k + 1, c.length - 1)];
  return c[k] + (nxt - c[k]) * (i - k);
}
function indexAt(t) {
  const c = cumTimes.value;
  if (c.length < 2 || !(t > 0)) return 0;
  if (t >= c[c.length - 1]) return c.length - 1;
  let lo = 0;
  let hi = c.length - 1;
  while (hi - lo > 1) { const m = (lo + hi) >> 1; if (c[m] <= t) lo = m; else hi = m; }
  return lo + (t - c[lo]) / (c[hi] - c[lo]);
}

export const currentTime = computed(() => timeAt(store.play.pos));

let raf = 0;
let last = 0;
function frame(now) {
  const dt = Math.max(0, (now - last) / 1000);   // the first frame's timestamp can precede `last`
  last = now;
  const t = timeAt(store.play.pos) + dt * store.play.speed;
  store.play.pos = indexAt(t);
  if (store.play.pos >= lastIndex.value) { pause(); return; }
  raf = requestAnimationFrame(frame);
}
export function pause() {
  store.play.playing = false;
  cancelAnimationFrame(raf);
  raf = 0;
}
export function play() {
  if (lastIndex.value < 1) return;
  if (store.play.pos >= lastIndex.value) store.play.pos = 0;
  store.play.playing = true;
  last = performance.now();
  raf = requestAnimationFrame(frame);
}
export function toggle() { store.play.playing ? pause() : play(); }

// Jump to the next / previous G-code block end. A cursor between block ends goes to the nearest one ahead / behind.
export function nextBlock() {
  pause();
  const p = store.play.pos;
  store.play.pos = Math.min(lastIndex.value, Math.floor(p + 1e-9) + 1);
}
export function prevBlock() {
  pause();
  const p = store.play.pos;
  store.play.pos = Math.max(0, Math.ceil(p - 1e-9) - 1);
}
export function toStart() { pause(); store.play.pos = 0; }
export function toEnd() { pause(); store.play.pos = lastIndex.value; }
export function seek(i) { pause(); store.play.pos = Math.min(lastIndex.value, Math.max(0, i)); }
