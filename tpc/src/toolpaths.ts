// Toolpaths the viewport draws (spec 8.2, D-36): the selected operation and every visible one.
// They come from the backend (get_operation_toolpath). They are derived from the project, so
// the cache is cleared whenever the project changes (an edit, Undo, Redo or Update model).
import { computed, markRaw, reactive, watch } from "vue";
import { useBrowserStore } from "./browser";
import { toolpathHeldBackBy } from "./picking";
import { notify, operationToolpath, session } from "./session";
import { decodeToolpath, type Toolpath } from "./toolpathCodec";

export const toolpaths = reactive<{ byOp: Record<string, Toolpath>; errors: Record<string, string> }>({
  byOp: {},
  errors: {},
});

// Bumped on every clear, so a read that started before the clear cannot fill the cache.
let generation = 0;

function clearAll() {
  generation++;
  for (const id of Object.keys(toolpaths.byOp)) delete toolpaths.byOp[id];
  for (const id of Object.keys(toolpaths.errors)) delete toolpaths.errors[id];
}

// The operations drawn now, in program order.
export function drawnIds(): string[] {
  const browser = useBrowserStore();
  return (session.summary?.operations ?? [])
    .filter((o) => browser.isVisible(o.id) || o.id === browser.selectedId)
    .filter((o) => !toolpathHeldBackBy(o.id))
    .map((o) => o.id);
}

async function load(opId: string) {
  const gen = generation;
  try {
    const tp = markRaw(decodeToolpath(await operationToolpath(opId)));
    if (gen !== generation) return;
    toolpaths.byOp[opId] = tp;
  } catch (err) {
    if (gen !== generation) return;
    // The reason is kept: an invalid operation has no toolpath, and the playback bar says so.
    toolpaths.errors[opId] = String(err);
    // A valid operation that the planner refuses has a green row and no path. Say why, for the
    // selected one (an invalid operation already shows its failed checks).
    const op = session.summary?.operations.find((o) => o.id === opId);
    if (op?.valid && opId === useBrowserStore().selectedId) notify(`${opId} has no toolpath: ${String(err)}`);
  }
}

// Reads the toolpaths that are drawn but not yet cached.
export function syncToolpaths() {
  for (const id of drawnIds()) {
    if (id in toolpaths.byOp || id in toolpaths.errors) continue;
    void load(id);
  }
}

// The selected operation's toolpath, or null while it loads or when it has none.
export const selectedToolpath = computed<Toolpath | null>(() => {
  const id = useBrowserStore().selectedId;
  return id && !toolpathHeldBackBy(id) ? toolpaths.byOp[id] ?? null : null;
});

// The selected operation's error, if it has no toolpath.
export const selectedToolpathError = computed<string>(() => {
  const id = useBrowserStore().selectedId;
  return id ? toolpaths.errors[id] ?? "" : "";
});

// What the viewport draws: each drawn toolpath with its data. The selected one is bright.
export const drawnLayers = computed(() =>
  drawnIds()
    .filter((id) => id in toolpaths.byOp)
    .map((id) => {
      const tp = toolpaths.byOp[id];
      return { selected: id === useBrowserStore().selectedId, data: tp.data, count: tp.count };
    }),
);

watch(
  () => session.summary,
  () => {
    clearAll();
    syncToolpaths();
  },
);
watch(
  () => useBrowserStore().selectedId,
  () => syncToolpaths(),
);
watch(
  () => useBrowserStore().hidden.join("|"),
  () => syncToolpaths(),
);
// A cleared card holds its operation's path back (picking.ts). OK applies the edit while the hold is
// still on, so the project change cannot read that path, and nothing else asks again once the card
// closes. Read it when the hold ends. Without this the path stays missing until the next change.
watch(
  () =>
    (session.summary?.operations ?? [])
      .filter((o) => toolpathHeldBackBy(o.id))
      .map((o) => o.id)
      .join("|"),
  () => syncToolpaths(),
);
