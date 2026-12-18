// Run with: node --experimental-strip-types --test src/viewport/pick.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
import { closestOnSegment, pickNearestVisible, type PickSegment } from "./pick.ts";

// A screen segment on the x axis from x0 to x1 at height y, with the same model ends.
function seg(id: number, x0: number, x1: number, y = 0, z = 0): PickSegment {
  return {
    id,
    screen: [
      { x: x0, y, z: 0 },
      { x: x1, y, z: 0 },
    ],
    world: [
      [x0, y, z],
      [x1, y, z],
    ],
  };
}

const anyVisible = () => true;

test("the nearest visible edge wins", () => {
  const segs = [seg(1, -10, 10, 5), seg(2, -10, 10, 2)];
  assert.equal(pickNearestVisible({ x: 0, y: 0 }, segs, 10, anyVisible), 2);
});

test("hidden segments near the pointer do not hide a visible edge further away", () => {
  // Twenty hidden segments sit 1 px from the pointer; one visible edge is 6 px away.
  const hidden = Array.from({ length: 20 }, (_, i) => seg(100 + i, -5, 5, 1));
  const visible = seg(7, -5, 5, 6, 0);
  const at = (p: [number, number, number]) => p[1] === 6;
  assert.equal(pickNearestVisible({ x: 0, y: 0 }, [...hidden, visible], 10, at), 7);
});

test("a segment counts by its closest point, not by its start vertex", () => {
  // The segment runs from x = -100 (hidden) to x = 10 (visible). The pointer is at x = 0, so the
  // closest point is on the visible part.
  const s: PickSegment = {
    id: 3,
    screen: [
      { x: -100, y: 0, z: 0 },
      { x: 10, y: 0, z: 0 },
    ],
    world: [
      [-100, 0, 0],
      [10, 0, 0],
    ],
  };
  const visible = (p: [number, number, number]) => p[0] > -50;
  assert.equal(pickNearestVisible({ x: 0, y: 0 }, [s], 10, visible), 3);
});

test("nothing within the radius gives null", () => {
  assert.equal(pickNearestVisible({ x: 0, y: 0 }, [seg(1, -10, 10, 50)], 10, anyVisible), null);
});

test("hidden edges within the radius give null", () => {
  assert.equal(pickNearestVisible({ x: 0, y: 0 }, [seg(1, -10, 10, 2)], 10, () => false), null);
});

test("segments beyond the far plane are skipped", () => {
  const far: PickSegment = {
    id: 9,
    screen: [
      { x: -10, y: 0, z: 2 },
      { x: 10, y: 0, z: 2 },
    ],
    world: [
      [-10, 0, 0],
      [10, 0, 0],
    ],
  };
  assert.equal(pickNearestVisible({ x: 0, y: 0 }, [far], 10, anyVisible), null);
});

test("closestOnSegment clamps to the ends", () => {
  const r = closestOnSegment({ x: 20, y: 0 }, { x: 0, y: 0 }, { x: 10, y: 0 });
  assert.equal(r.t, 1);
  assert.equal(r.d, 10);
});
