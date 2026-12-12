// The pictures the desktop app took on a system-wide key press, kept by the shell for the plugin
// whose key it was (wiki: Screenshot plugin, "5. Shell: wiring the key"). The plugin's views get
// only the handle, in the command's notice, and give it back as `ui-capture`'s `handle`; the
// pixels stay in the app until the shell takes them. A handle is honoured only for the plugin and
// workspace it was given to, once, and only while the app still holds it (30 s): a view cannot
// open another plugin's picture by guessing or passing its handle along.

import type { CaptureInfo } from "@bindings/CaptureInfo";

/** As the app: a handle is good for 30 s. */
export const HELD_MS = 30_000;
/** As the app, at most two at a time; the oldest goes. */
const MAX_HELD = 2;

interface Held {
  workspace: string;
  plugin: string;
  info: CaptureInfo;
  at: number;
}

export interface HeldCaptures {
  /** Keeps `info` for `plugin` in `workspace`. */
  hold(workspace: string, plugin: string, info: CaptureInfo): void;
  /** The capture `handle` names if it was given to that plugin there and is still fresh; once. */
  claim(workspace: string, plugin: string, handle: string): CaptureInfo | null;
}

export function createHeldCaptures(clock: () => number = () => performance.now()): HeldCaptures {
  const held: Held[] = [];
  const drop = (now: number) => {
    for (let i = held.length - 1; i >= 0; i--) {
      const h = held[i];
      if (h !== undefined && now - h.at > HELD_MS) held.splice(i, 1);
    }
  };
  return {
    hold(workspace, plugin, info) {
      const now = clock();
      drop(now);
      held.push({ workspace, plugin, info, at: now });
      while (held.length > MAX_HELD) held.shift();
    },
    claim(workspace, plugin, handle) {
      drop(clock());
      const i = held.findIndex((h) => h.info.handle === handle);
      const h = held[i];
      if (h?.workspace !== workspace || h.plugin !== plugin) return null;
      held.splice(i, 1);
      return h.info;
    },
  };
}

/** The window's. */
export const heldCaptures = createHeldCaptures();
