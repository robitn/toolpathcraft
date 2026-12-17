// Decodes the binary toolpath packed by tpc_core::preview::pack (get_operation_toolpath).
// Layout (little-endian): u32 segment count, then f32[9] per segment in program order:
// from x, y, z; to x, y, z; feed (mm/min); rapid flag (1 or 0); block index.

export const SEG_STRIDE = 9;

export interface Toolpath {
  count: number;
  // SEG_STRIDE floats per segment, as above.
  data: Float32Array;
  // Number of distinct planner blocks (G-code blocks) in the path.
  blockCount: number;
}

export function decodeToolpath(buffer: ArrayBuffer): Toolpath {
  const view = new DataView(buffer);
  const count = view.getUint32(0, true);
  const expected = 4 + count * SEG_STRIDE * 4;
  if (buffer.byteLength !== expected) {
    throw new Error(`toolpath buffer is ${buffer.byteLength} bytes, expected ${expected}`);
  }
  // Copy into an aligned array: slice() gives the typed array its own buffer at offset 0.
  const data = new Float32Array(buffer.slice(4, expected));
  let blockCount = 0;
  let last = -1;
  for (let i = 0; i < count; i++) {
    const block = data[i * SEG_STRIDE + 8];
    if (block !== last) {
      blockCount++;
      last = block;
    }
  }
  return { count, data, blockCount };
}
