// The unlock prompt's request, for the one prompt the app draws (ui/secrets/UnlockPrompt.tsx):
// opened from Settings › Secrets, a plugin's secret setting, a locked `secret` card, the locked
// line under a failed call and the "store is locked" toast, each saying what needs the secret.

import { createSignal } from "solid-js";

export interface UnlockRequest {
  /** The plugin that needs a secret, by name, when known. */
  plugin?: string;
  /** Its reference, `secret:<plugin>/<id>`, when known. */
  secret?: string;
  /** The workspace it was needed in, by name, when known. */
  workspace?: string;
  /** Called once the store was unlocked from this request (not on Not now). */
  onUnlocked?: () => void;
}

const [request, setRequest] = createSignal<UnlockRequest | null>(null);

/** What the open prompt was asked for; null while it is closed. */
export const unlockRequest = request;

export function askUnlock(why: UnlockRequest = {}): void {
  setRequest({ ...why });
}

export function closeUnlock(): void {
  setRequest(null);
}
