// The cutter the viewport draws at the playback cursor (spec 8.9). While an operation card is open,
// the card publishes its tool, staged choice included, so the drawing follows the card before OK.
// With no card open, the selected operation's saved tool is drawn. It is null when neither exists.
// Sizes are in mm, measured from the tool tip.
import { computed, ref } from "vue";
import { useBrowserStore } from "./browser";
import { session } from "./session";

export interface CutterPreview {
  diameter: number;
  // The cutting part: the flute diameter and its length from the tip.
  fluteLength: number;
  // The shank above the flutes, up to the overall length.
  shankDiameter: number;
  overallLength: number;
}

// Set by the open operation card, cleared when it closes.
export const cardCutter = ref<CutterPreview | null>(null);

const selectedCutter = computed<CutterPreview | null>(() => {
  const id = useBrowserStore().selectedId;
  const t = session.summary?.operations.find((o) => o.id === id)?.tool;
  return t
    ? { diameter: t.diameter, fluteLength: t.fluteLength, shankDiameter: t.shankDiameter, overallLength: t.overallLength }
    : null;
});

export const cutterPreview = computed<CutterPreview | null>(() => cardCutter.value ?? selectedCutter.value);
