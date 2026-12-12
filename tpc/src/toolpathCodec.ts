// Decodes the binary preview packed by tpc_core::preview::pack.
// Layout (little-endian): u32 cutCount, u32 rapidCount,
// then f32[6] per cut segment, then f32[6] per rapid segment (from xyz, to xyz).

export interface DecodedToolpaths {
  cuts: Float32Array;
  rapids: Float32Array;
  cutCount: number;
  rapidCount: number;
}

export function decodeToolpaths(buffer: ArrayBuffer): DecodedToolpaths {
  const view = new DataView(buffer);
  const cutCount = view.getUint32(0, true);
  const rapidCount = view.getUint32(4, true);
  const cutBytes = cutCount * 6 * 4;
  const rapidBytes = rapidCount * 6 * 4;
  const expected = 8 + cutBytes + rapidBytes;
  if (buffer.byteLength !== expected) {
    throw new Error(`toolpath buffer is ${buffer.byteLength} bytes, expected ${expected}`);
  }
  // Copy into aligned arrays: slice() gives each typed array its own buffer at offset 0.
  const cuts = new Float32Array(buffer.slice(8, 8 + cutBytes));
  const rapids = new Float32Array(buffer.slice(8 + cutBytes, expected));
  return { cuts, rapids, cutCount, rapidCount };
}
