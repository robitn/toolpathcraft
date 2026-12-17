// The one Pinia instance (spec 8.5). It is made active on import, so the UI stores can be used
// by module-level watchers (toolpaths.ts, playback.ts) before the app mounts. main.ts installs
// the same instance on the app.
import { createPinia, setActivePinia } from "pinia";

export const pinia = createPinia();
setActivePinia(pinia);
