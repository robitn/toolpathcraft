// Browser state that is not a project edit (spec 8.2, 8.7): the selected operation, the
// visibility toggles, and the operations view. Selection and visibility are not undoable and
// are not written to the project. The Pinia store is useBrowserStore (spec 8.5). The card
// position and the view are saved in ui-state.json by the commands in session.ts.
import { defineStore } from "pinia";
import "./pinia";

export type OperationsView = "sequence" | "by-tool";

// The active setup is where new operations go (D-66). It is session state: not undoable and not
// saved in the project. resolveActiveSetup gives the setup it stands for, falling back to the first.
export function resolveActiveSetup(setups: { id: string }[], activeId: string | null): string | null {
  if (activeId && setups.some((s) => s.id === activeId)) return activeId;
  return setups[0]?.id ?? null;
}

export const useBrowserStore = defineStore("browser", {
  state: () => ({
    selectedId: null as string | null,
    hidden: [] as string[],
    view: "sequence" as OperationsView,
    // The setup folders that are collapsed (D-66). Folders are open by default.
    closedSetups: [] as string[],
    activeSetupId: null as string | null,
    // The setups whose stock box is hidden. A setup's box is hidden when its browser row loses focus
    // and shown again when the row takes focus. Boxes start shown.
    stockHidden: [] as string[],
    // The setup whose browser row has focus. Its origin triad is drawn in the viewport (spec 8.9).
    focusedSetupId: null as string | null,
    // The setup whose Setup card is open (D-66). The card is a manager (managers.ts).
    setupCardId: null as string | null,
    operationsOpen: true,
    // The operation whose card is open (spec 8.4, D-43). While it is set the tree is locked.
    editingId: null as string | null,
    // The operation the ribbon has just added, while its card is open. Cancel removes it (spec 8.4).
    newOperationId: null as string | null,
    // Where the floating card sits, in window pixels. Saved in ui-state.json (spec 8.5).
    cardPos: { x: 420, y: 96 } as { x: number; y: number },
  }),
  actions: {
    selectOperation(id: string) {
      this.selectedId = id;
    },
    openEditor(id: string, isNew = false) {
      this.selectedId = id;
      this.editingId = id;
      this.newOperationId = isNew ? id : null;
    },
    closeEditor() {
      this.editingId = null;
      this.newOperationId = null;
    },
    isVisible(id: string): boolean {
      return !this.hidden.includes(id);
    },
    toggleVisible(id: string) {
      this.hidden = this.isVisible(id) ? [...this.hidden, id] : this.hidden.filter((h) => h !== id);
    },
    setView(view: OperationsView) {
      this.view = view;
    },
    isSetupOpen(id: string): boolean {
      return !this.closedSetups.includes(id);
    },
    toggleSetup(id: string) {
      this.closedSetups = this.isSetupOpen(id) ? [...this.closedSetups, id] : this.closedSetups.filter((s) => s !== id);
    },
    setActiveSetup(id: string) {
      this.activeSetupId = id;
    },
    setFocusedSetup(id: string | null) {
      this.focusedSetupId = id;
    },
    setStockShown(id: string, shown: boolean) {
      this.stockHidden = shown ? this.stockHidden.filter((s) => s !== id) : [...this.stockHidden.filter((s) => s !== id), id];
    },
    openSetupCard(id: string) {
      this.setupCardId = id;
    },
    closeSetupCard() {
      this.setupCardId = null;
    },
    // Applies the saved UI state at start-up (spec 8.5). Each part is optional.
    applyUiState(ui: { card: { x: number; y: number } | null; operationsView: OperationsView | null }) {
      if (ui.card) this.cardPos = { x: ui.card.x, y: ui.card.y };
      if (ui.operationsView) this.view = ui.operationsView;
    },
  },
});
