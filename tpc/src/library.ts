// Types and Tauri calls for the tool library and the machine profiles (spec 4.3, 7.2, 8.6).
// The shapes match tpc-core: tool.rs (camelCase) and profile.rs (snake_case). Every value is
// stored in mm. Save returns the backend's failed checks as an array of strings.
import { invoke } from "@tauri-apps/api/core";

export type ToolKind = "flat_endmill" | "ball_endmill" | "drill" | "face_mill";

export interface HolderSegment {
  height: number;
  lowerDiameter: number;
  upperDiameter: number;
}

export interface Holder {
  gaugeLength: number;
  segments: HolderSegment[];
}

export interface Tool {
  id: string;
  number: number;
  name: string;
  type: ToolKind;
  diameter: number;
  flutes: number;
  cornerRadius: number;
  fluteLength: number;
  shoulderLength: number;
  overallLength: number;
  shankDiameter: number;
  holder: Holder;
  // Material presets of this tool (D-62). A preset is for this tool, so it has no kind of its own.
  presets: Preset[];
  [extra: string]: unknown;
}

// A material preset (D-62): surface speed in m/min and chip load in mm per tooth, for one material
// on the tool it belongs to.
export interface Preset {
  id: string;
  name: string;
  material: string;
  surfaceSpeed: number;
  chipLoad: number;
  [extra: string]: unknown;
}

export interface ToolLibrary {
  schemaVersion: number;
  units: string;
  tools: Tool[];
  [extra: string]: unknown;
}

export type RetractStyle = "G53_G0_Z0" | "clearance_plane";
export type G0Interpolation = "per_axis" | "linear";

export interface Travel {
  x: [number, number];
  y: [number, number];
  z: [number, number];
}

export interface AAxis {
  enabled: boolean;
  sign?: number | null;
  travel_deg?: [number, number] | null;
}

// Optional fields are left out (or null) when unset. A required range or pair is an array.
export interface MachineProfile {
  name?: string | null;
  dialect: string;
  g0_interpolation: G0Interpolation;
  clearance_z?: number | null;
  z_max_mm?: number | null;
  rapid_feed?: number | null;
  max_spindle_rpm?: number | null;
  max_feed_mm_min?: number | null;
  units: string;
  allowed_strategies: string[];
  retract_style?: RetractStyle | null;
  travel_mm?: Travel | null;
  home_mm?: [number, number, number] | null;
  spindle_nose?: { diameter: number; gauge_length: number } | null;
  a_axis?: AAxis | null;
  rotary_center_mm?: [number, number, number] | null;
  retract_margin_mm?: number | null;
  flute_margin_mm?: number | null;
  angle_tolerance_deg?: number | null;
  grid_mm?: number | null;
  [extra: string]: unknown;
}

export interface ProfileEntry {
  id: string;
  name: string | null;
  error: string | null;
}

// Tauri rejects with the backend's Err value. A check failure is an array of messages. Anything
// else (a bad argument, a missing file) is a single string.
export function failedChecks(e: unknown): string[] {
  if (Array.isArray(e)) return e.map(String);
  return [String(e)];
}

export const getToolLibrary = () => invoke<ToolLibrary>("get_tool_library");
// The "Default preset" a new tool starts with, for its kind (spec 8.6.1). The id is empty; the caller sets it.
export const getDefaultPreset = (kind: ToolKind) => invoke<Preset>("get_default_preset", { kind });
export const saveToolLibraryFile = (library: ToolLibrary) =>
  invoke<void>("save_tool_library_file", { library });

export const listMachineProfiles = () => invoke<ProfileEntry[]>("list_machine_profiles");
export const getMachineProfile = (id: string) => invoke<MachineProfile>("get_machine_profile", { id });
export const saveMachineProfile = (id: string, profile: MachineProfile) =>
  invoke<void>("save_machine_profile", { id, profile });
export const deleteMachineProfile = (id: string) => invoke<void>("delete_machine_profile", { id });
