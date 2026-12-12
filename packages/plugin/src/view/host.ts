// Calls a view makes to Papote itself rather than to its plugin's backend: watching paths of the
// plugin's granted folders (`papote:watch`) and showing a folder in the file manager
// (`papote:reveal`). Both go over the view's ordinary `call`, under handler names no backend can
// have; the shell answers them (`shell/src/plugins/hostCalls.ts`) and the server is the authority:
// `fs.watch` places each path in the plugin's granted folders and `plugin.reveal` needs
// `permissions.host: ["reveal"]` in the grant.
//
// A change arrives as the view event `fs.changed` `{ id, paths }`.

/** The part of a view these helpers need. */
export interface HostLink {
  call(handler: string, args: Record<string, unknown>): Promise<unknown>;
  /** Listens to the view event `name` (many listeners per name). */
  onEvent(name: string, fn: (data: unknown) => unknown): void;
}

/** A watch that was asked for. */
export interface PathWatch {
  /** Stops it. Safe to call twice, and after the view ended. */
  stop(): Promise<void>;
}

/** The event the server tells a change as. */
export const FS_CHANGED = "fs.changed";

/** The most paths one watch names, and the most watches a plugin holds at once (the server's limits). */
export const WATCH_MAX_PATHS = 16;
export const WATCH_MAX_WATCHES = 8;

/** The helpers, bound to a view. */
export interface Host {
  /**
   * Tells `onChange` the paths that changed, now and then, within a second or two of the change,
   * for the paths of the plugin's granted folders (absolute, or relative to its first granted
   * folder, `${workspace}` for most plugins; `"."` names that folder itself, its entries one level
   * deep, as for any folder). A path that does not exist yet may be watched. The
   * first look is silent: ask for the current state yourself. `id` names the watch in this view
   * (1 to 48 letters, digits, `_`, `.`, `-`); watching again with the same `id` replaces its paths.
   * Rejects when a path is outside the granted folders, or when the view has too many watches.
   * It ends with the view; `stop()` ends it sooner.
   */
  watch(id: string, paths: readonly string[], onChange: (changed: string[]) => void): Promise<PathWatch>;
  /**
   * Shows `path` in the computer's file manager: the folder itself, or the folder holding a file.
   * Needs `permissions.host: ["reveal"]`. Rejects with the reason when it is not granted, the path
   * is not there or no file manager could start (a hosted server has none).
   */
  reveal(path: string): Promise<void>;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** The strings of `value`, when it is a list of them. */
function strings(value: unknown): string[] | null {
  return Array.isArray(value) && value.every((v): v is string => typeof v === "string") ? value : null;
}

/** Builds the helpers on `link`. The change listener is added on the first `watch`. */
export function createHost(link: HostLink): Host {
  /** Watches by the id the shell gave (its own prefix in front of the view's). */
  const listeners = new Map<string, (changed: string[]) => void>();
  let listening = false;

  function listen(): void {
    if (listening) return;
    listening = true;
    link.onEvent(FS_CHANGED, (data) => {
      if (!isRecord(data) || typeof data.id !== "string") return;
      const changed = strings(data.paths);
      const fn = listeners.get(data.id);
      if (changed !== null && fn !== undefined) fn(changed);
    });
  }

  return {
    async watch(id, paths, onChange) {
      listen();
      const answer = await link.call("papote:watch", { id, paths: [...paths] });
      const full = isRecord(answer) && typeof answer.id === "string" ? answer.id : null;
      if (full === null) throw new Error("papote:watch answered no id");
      listeners.set(full, onChange);
      let stopped = false;
      return {
        async stop() {
          if (stopped) return;
          stopped = true;
          listeners.delete(full);
          try {
            await link.call("papote:unwatch", { id });
          } catch {
            // The view or the connection is gone: the server ended the watch with it.
          }
        },
      };
    },
    async reveal(path) {
      await link.call("papote:reveal", { path });
    },
  };
}
