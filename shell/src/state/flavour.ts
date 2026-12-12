// Which Papote runs: "dev" (run from source) or "release". The desktop app tells (`app_flavour`),
// asked once at start-up. Outside the app (a browser, the mock IPC) or when the ask fails, a Vite
// dev server (`import.meta.env.DEV`) counts as dev and a built bundle as release.

import type { Flavour } from "@bindings/Flavour";
import { createSignal } from "solid-js";
import { isTauri } from "./external";
import { tauriBridge } from "./tauriBridge";

const fallback = (): Flavour => (import.meta.env.DEV ? "dev" : "release");

const [flavour, setFlavour] = createSignal<Flavour>(fallback());

/** The flavour, reactive; the fallback until the app has answered. */
export { flavour };

/** Asks the app once; a failed ask keeps the fallback. */
export async function loadFlavour(): Promise<void> {
  if (!isTauri()) return;
  try {
    const answer = await (await tauriBridge()).invoke<Flavour>("app_flavour");
    setFlavour(answer);
  } catch {
    // keep the fallback
  }
}
