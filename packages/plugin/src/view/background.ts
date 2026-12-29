// A view's side of background activities (background.ts): `beginBackground` and `trackBackground`
// of `@papote/plugin/view`. Declaring one never breaks the work it describes: a refused begin (too
// many at once, a shell older than the tray) gives a task that shows nothing, and an update or an
// end that fails is dropped. The shell ends a view's activities when the view goes.

import { BACKGROUND_BEGIN, BACKGROUND_END, BACKGROUND_UPDATE, backgroundFields, type BackgroundChange, type BackgroundOptions } from "../background.js";

/** The part of a view these helpers need. */
export interface BackgroundLink {
  call(handler: string, args: Record<string, unknown>): Promise<unknown>;
}

/** One activity the view declared. */
export interface BackgroundTask {
  /** Whether the tray shows it: false when the shell refused it. */
  readonly shown: boolean;
  /** Changes its label, detail, estimate or progress (`null` clears one). Never rejects. */
  update(change: BackgroundChange): Promise<void>;
  /** Ends it. Safe to call twice, and after the view ended. Never rejects. */
  end(): Promise<void>;
}

/** The helpers, bound to a view. */
export interface Background {
  /**
   * Shows `label` in the tray of the status bar until the task's `end()`. Always end what you
   * begin (a `finally`), or use `track`. Rejects only for arguments that are not a label, a
   * detail, an estimate or a progress; a begin the shell refuses resolves with a task not `shown`.
   */
  begin(label: string, options?: BackgroundOptions): Promise<BackgroundTask>;
  /**
   * Runs `work` with the activity shown while it runs, ended when it settles, whichever way.
   * `work` starts at once (it does not wait for the tray) and its result or error is passed on.
   */
  track<T>(label: string, work: (task: BackgroundTask) => Promise<T> | T, options?: BackgroundOptions): Promise<T>;
}

const INERT: BackgroundTask = { shown: false, update: () => Promise.resolve(), end: () => Promise.resolve() };

/** Builds the helpers on `link`. */
export function createBackground(link: BackgroundLink): Background {
  /** A call whose failure is the tray's loss only. */
  const quiet = async (handler: string, args: Record<string, unknown>): Promise<void> => {
    try {
      await link.call(handler, args);
    } catch {
      // Ended already, the view or the connection gone: the work goes on either way.
    }
  };

  async function begin(label: string, options: BackgroundOptions = {}): Promise<BackgroundTask> {
    const fields = backgroundFields({ ...options, label }, "begin");
    if (typeof fields === "string") throw new TypeError(fields);
    let id: unknown;
    try {
      const answer = await link.call(BACKGROUND_BEGIN, { ...fields });
      id = typeof answer === "object" && answer !== null ? (answer as { id?: unknown }).id : undefined;
    } catch {
      return INERT;
    }
    if (typeof id !== "string") return INERT;
    const own = id;
    let ended = false;
    return {
      shown: true,
      async update(change) {
        if (ended) return;
        const changed = backgroundFields({ ...change }, "update");
        if (typeof changed === "string") return;
        await quiet(BACKGROUND_UPDATE, { id: own, ...changed });
      },
      async end() {
        if (ended) return;
        ended = true;
        await quiet(BACKGROUND_END, { id: own });
      },
    };
  }

  return {
    begin,
    async track(label, work, options) {
      // A label that does not read shows nothing; the work runs all the same.
      const begun = begin(label, options).catch(() => INERT);
      const task: BackgroundTask = {
        shown: true,
        update: (change) => begun.then((t) => t.update(change)),
        end: () => begun.then((t) => t.end()),
      };
      try {
        return await work(task);
      } finally {
        void task.end();
      }
    },
  };
}
