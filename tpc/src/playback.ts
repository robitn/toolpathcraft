// Playback of the selected operation's toolpath (spec 8.2, M1b step 5). Ported from the
// mockup's playback.js: the cursor moves by elapsed time along the path, so it glides along
// each move instead of jumping to its end. The time of each move comes from its length and its
// feed (a rapid uses the rapid rate). The times are an estimate, not a machine simulation.
import { computed, reactive, watch } from "vue";
import { useBrowserStore } from "./browser";
import { selectedToolpath } from "./toolpaths";
import { SEG_STRIDE, type Toolpath } from "./toolpathCodec";

export const SPEEDS = [1, 5, 10, 20, 50];

// `pos` is a fractional segment index: 0 at the start, the segment count at the end.
export const play = reactive({ playing: false, speed: 10, pos: 0 });

export interface Timing {
  // Seconds at the start of each segment. The last entry is the total time.
  start: Float64Array;
  // The 1-based block (G-code block) number of each segment, in program order.
  ordinal: Uint32Array;
  // Positions where a block ends (the cursor at a block end).
  ends: number[];
}

const timings = new WeakMap<Toolpath, Timing>();

export function timingOf(tp: Toolpath): Timing {
  const hit = timings.get(tp);
  if (hit) return hit;
  const n = tp.count;
  const d = tp.data;
  const start = new Float64Array(n + 1);
  const ordinal = new Uint32Array(n);
  const ends: number[] = [];
  let block = -1;
  let ord = 0;
  for (let i = 0; i < n; i++) {
    const o = i * SEG_STRIDE;
    const len = Math.hypot(d[o + 3] - d[o], d[o + 4] - d[o + 1], d[o + 5] - d[o + 2]);
    const feed = Math.max(d[o + 6], 1);
    start[i + 1] = start[i] + len / (feed / 60);
    const b = d[o + 8];
    if (b !== block) {
      if (i > 0) ends.push(i);
      block = b;
      ord++;
    }
    ordinal[i] = ord;
  }
  ends.push(n);
  const t = { start, ordinal, ends };
  timings.set(tp, t);
  return t;
}

function timeAt(tm: Timing, pos: number): number {
  const n = tm.start.length - 1;
  if (pos <= 0) return 0;
  if (pos >= n) return tm.start[n];
  const k = Math.floor(pos);
  return tm.start[k] + (tm.start[k + 1] - tm.start[k]) * (pos - k);
}

function posAt(tm: Timing, t: number): number {
  const n = tm.start.length - 1;
  if (t <= 0) return 0;
  if (t >= tm.start[n]) return n;
  // The last segment that starts at or before t.
  let lo = 0;
  let hi = n - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (tm.start[mid] <= t) lo = mid;
    else hi = mid - 1;
  }
  const span = tm.start[lo + 1] - tm.start[lo];
  return lo + (span > 0 ? (t - tm.start[lo]) / span : 0);
}

export interface Cursor {
  x: number;
  y: number;
  z: number;
  rapid: boolean;
  // 1-based block number, and the block count of the path.
  block: number;
  blockCount: number;
}

// Where the cursor is on the path. The cursor is at the start when the path is empty.
export function cursorAt(tp: Toolpath, pos: number): Cursor {
  const n = tp.count;
  const d = tp.data;
  const blockCount = tp.blockCount;
  if (n === 0) return { x: 0, y: 0, z: 0, rapid: true, block: 0, blockCount };
  const k = Math.min(Math.floor(pos), n - 1);
  const f = pos >= n ? 1 : pos - k;
  const o = k * SEG_STRIDE;
  const tm = timingOf(tp);
  return {
    x: d[o] + (d[o + 3] - d[o]) * f,
    y: d[o + 1] + (d[o + 4] - d[o + 1]) * f,
    z: d[o + 2] + (d[o + 5] - d[o + 2]) * f,
    rapid: d[o + 7] === 1,
    block: tm.ordinal[k],
    blockCount,
  };
}

// The cursor on the selected operation's path, or null when there is no path.
export const cursor = computed<Cursor | null>(() => {
  const tp = selectedToolpath.value;
  return tp ? cursorAt(tp, play.pos) : null;
});

// Elapsed and total times of the selected path, in seconds.
export const currentTime = computed(() => {
  const tp = selectedToolpath.value;
  return tp ? timeAt(timingOf(tp), play.pos) : 0;
});
export const totalTime = computed(() => {
  const tp = selectedToolpath.value;
  return tp ? timingOf(tp).start[tp.count] : 0;
});
export const endPos = computed(() => selectedToolpath.value?.count ?? 0);

let raf = 0;
let last = 0;

function frame(now: number) {
  const tp = selectedToolpath.value;
  if (!tp) {
    pause();
    return;
  }
  const tm = timingOf(tp);
  const dt = Math.max(0, (now - last) / 1000);
  last = now;
  play.pos = posAt(tm, timeAt(tm, play.pos) + dt * play.speed);
  if (play.pos >= tp.count) {
    pause();
    return;
  }
  raf = requestAnimationFrame(frame);
}

export function pause() {
  play.playing = false;
  cancelAnimationFrame(raf);
  raf = 0;
}

export function startPlaying() {
  const tp = selectedToolpath.value;
  if (!tp || tp.count < 1) return;
  if (play.pos >= tp.count) play.pos = 0;
  play.playing = true;
  last = performance.now();
  raf = requestAnimationFrame(frame);
}

export function toggle() {
  if (play.playing) pause();
  else startPlaying();
}

// Forward to the next block end, or back to the previous one. A cursor between block ends
// goes to the nearest one ahead or behind.
export function nextBlock() {
  pause();
  const tp = selectedToolpath.value;
  if (!tp) return;
  const ends = timingOf(tp).ends;
  const hit = ends.find((e) => e > play.pos + 1e-9);
  play.pos = hit ?? tp.count;
}

export function prevBlock() {
  pause();
  const tp = selectedToolpath.value;
  if (!tp) return;
  const starts = [0, ...timingOf(tp).ends.slice(0, -1)];
  const hit = [...starts].reverse().find((s) => s < play.pos - 1e-9);
  play.pos = hit ?? 0;
}

export function toStart() {
  pause();
  play.pos = 0;
}

export function toEnd() {
  pause();
  play.pos = endPos.value;
}

export function seek(pos: number) {
  pause();
  play.pos = Math.min(endPos.value, Math.max(0, pos));
}

// A new operation or a changed path starts at the beginning (the mockup's rule).
watch(selectedToolpath, () => {
  pause();
  play.pos = 0;
});
watch(
  () => useBrowserStore().selectedId,
  () => {
    pause();
    play.pos = 0;
  },
);
