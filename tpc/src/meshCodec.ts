// Decodes the binary mesh packed by tpc-geom::pack_mesh_for_ipc.
// Layout (little-endian): u32 V, u32 I, f32[3V] positions, f32[3V] normals, u32[I] indices,
// u32[I/3] face number of each triangle (D-81). 0xFFFFFFFF = a triangle with no known face.

export interface DecodedMesh {
  positions: Float32Array;
  normals: Float32Array;
  indices: Uint32Array;
  // The model face of each triangle (the same numbers the face picks use).
  faceOfTriangle: Uint32Array;
  vertexCount: number;
  indexCount: number;
}

export function decodeMesh(buffer: ArrayBuffer): DecodedMesh {
  const view = new DataView(buffer);
  const vertexCount = view.getUint32(0, true);
  const indexCount = view.getUint32(4, true);
  const triangleCount = indexCount / 3;
  const floatBytes = vertexCount * 3 * 4;
  const posOffset = 8;
  const normOffset = posOffset + floatBytes;
  const idxOffset = normOffset + floatBytes;
  const faceOffset = idxOffset + indexCount * 4;
  const expected = faceOffset + triangleCount * 4;
  if (buffer.byteLength !== expected) {
    throw new Error(`mesh buffer is ${buffer.byteLength} bytes, expected ${expected}`);
  }
  // Copy into aligned arrays: slice() gives each typed array its own buffer at offset 0.
  const positions = new Float32Array(buffer.slice(posOffset, normOffset));
  const normals = new Float32Array(buffer.slice(normOffset, idxOffset));
  const indices = new Uint32Array(buffer.slice(idxOffset, faceOffset));
  const faceOfTriangle = new Uint32Array(buffer.slice(faceOffset, expected));
  return { positions, normals, indices, faceOfTriangle, vertexCount, indexCount };
}
