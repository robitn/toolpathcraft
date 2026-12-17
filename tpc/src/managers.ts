// Which library manager dialog is open (spec 8.6). The Ribbon's Manage section and the browser
// tree's Tool Library link open them. Only one is open at a time. The Pinia store is
// useManagersStore (spec 8.5).
import { defineStore } from "pinia";
import "./pinia";

// "machineChoice" is Setup > Machine: it copies a library profile into the project (spec 7.2, D-65).
// "setup" is the Setup card of the setup named in the browser store (D-66).
export type ManagerName = "tools" | "machine" | "machineChoice" | "setup";

export const useManagersStore = defineStore("managers", {
  state: () => ({ open: null as ManagerName | null }),
  actions: {
    openManager(name: ManagerName) {
      this.open = name;
    },
    closeManager() {
      this.open = null;
    },
  },
});
