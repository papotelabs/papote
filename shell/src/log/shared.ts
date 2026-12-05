// The shell's one log store, its caps following Settings › General › Logs as they change.

import { createEffect, createRoot, on } from "solid-js";
import { logPrefs } from "../state/logPrefs";
import { LogStore } from "./store";

export const logStore = new LogStore(logPrefs);

createRoot(() => {
  createEffect(on(logPrefs, () => { logStore.prefsChanged(); }, { defer: true }));
});
