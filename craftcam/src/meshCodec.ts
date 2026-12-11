// Decodes the binary mesh packed by craftcam-geom::pack_mesh_for_ipc.
// Layout (little-endian): u32 V, u32 I, f32[3V] positions, f32[3V] normals, u32[I] indices.

export interface DecodedMesh {
  positions: Float32Array;
  normals: Float32Array;
  indices: Uint32Array;
  vertexCount: number;
  indexCount: number;
}

export function decodeMesh(buffer: ArrayBuffer): DecodedMesh {
  const view = new DataView(buffer);
  const vertexCount = view.getUint32(0, true);
  const indexCount = view.getUint32(4, true);
  const floatBytes = vertexCount * 3 * 4;
  const posOffset = 8;
  const normOffset = posOffset + floatBytes;
  const idxOffset = normOffset + floatBytes;
  const expected = idxOffset + indexCount * 4;
  if (buffer.byteLength !== expected) {
    throw new Error(`mesh buffer is ${buffer.byteLength} bytes, expected ${expected}`);
  }
  // Copy into aligned arrays: slice() gives each typed array its own buffer at offset 0.
  const positions = new Float32Array(buffer.slice(posOffset, normOffset));
  const normals = new Float32Array(buffer.slice(normOffset, idxOffset));
  const indices = new Uint32Array(buffer.slice(idxOffset, expected));
  return { positions, normals, indices, vertexCount, indexCount };
}
