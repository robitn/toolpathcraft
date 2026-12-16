// Browser state that is not a project edit (spec 8.2, 8.7): the selected operation, the
// visibility toggles, and the operations view. Selection and visibility are not undoable and
// are not written to the project. Persistence of the view choice in ui-state.json is not built yet.
import { reactive } from "vue";

export type OperationsView = "sequence" | "by-tool";

export const browser = reactive<{
  selectedId: string | null;
  hidden: string[];
  view: OperationsView;
  setupOpen: boolean;
  operationsOpen: boolean;
  // The operation whose card is open (spec 8.4, D-43). While it is set the tree is locked.
  editingId: string | null;
  // Where the floating card sits, in window pixels. Kept in memory only for now; ui-state.json
  // persistence is not built yet.
  cardPos: { x: number; y: number };
}>({
  selectedId: null,
  hidden: [],
  view: "sequence",
  setupOpen: true,
  operationsOpen: true,
  editingId: null,
  cardPos: { x: 420, y: 96 },
});

export function selectOperation(id: string) {
  browser.selectedId = id;
}

export function openEditor(id: string) {
  browser.selectedId = id;
  browser.editingId = id;
}

export function closeEditor() {
  browser.editingId = null;
}

export function isVisible(id: string): boolean {
  return !browser.hidden.includes(id);
}

export function toggleVisible(id: string) {
  browser.hidden = isVisible(id) ? [...browser.hidden, id] : browser.hidden.filter((h) => h !== id);
}

export function setView(view: OperationsView) {
  browser.view = view;
}
