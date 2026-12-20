// A view's background activities (packages/plugin/src/background.ts): the host calls
// `papote:background.begin`, `.update` and `.end`, which the shell turns into the server's
// `background.*` methods, declared for the view's own plugin and workspace. Those come from the
// shell's props, never from what the worker sent, and only the checked fields of its arguments go
// on. The view names an activity by the id the shell gave it for this view (`b1`, `b2`…), never
// by the server's, so it reaches no other view's and none of the shell's own.
//
// A view runs VIEW_BACKGROUND_MAX at once at most; its changes are paced and merged by the
// tracker (api/backgroundTracker.ts), so a chatty view costs one update each quarter second; and
// everything it left running ends with it (`end`, called when the view goes or its worker stops).

import { BACKGROUND_BEGIN, BACKGROUND_END, BACKGROUND_UPDATE, VIEW_BACKGROUND_MAX, backgroundFields } from "@papote/plugin";
import type { BackgroundHandle, BackgroundTracker } from "../api/backgroundTracker";

/** The prefix of the host calls this module answers. */
const PREFIX = "papote:background.";

export class ViewBackground {
  /** The view's activities, by the id the view knows each by. */
  private readonly running = new Map<string, BackgroundHandle>();
  private made = 0;
  private ended = false;

  constructor(
    private readonly tracker: Pick<BackgroundTracker, "begin">,
    private readonly workspace: string,
    private readonly plugin: string,
  ) {}

  /** Whether `handler` is one of the background host calls. */
  static handles(handler: string): boolean {
    return handler.startsWith(PREFIX);
  }

  /** Does the host call; throws with the reason when its arguments are wrong or the view runs too many. */
  call(handler: string, args: Record<string, unknown>): { id: string } | Record<string, never> {
    switch (handler) {
      case BACKGROUND_BEGIN:
        return this.begin(args);
      case BACKGROUND_UPDATE:
        return this.update(args);
      case BACKGROUND_END:
        return this.finish(args);
      default:
        throw new Error(`unknown host call ${handler}`);
    }
  }

  /** The view ended: so does everything it left running. */
  end(): void {
    this.ended = true;
    for (const handle of this.running.values()) handle.end();
    this.running.clear();
  }

  private begin(args: Record<string, unknown>): { id: string } {
    const fields = backgroundFields(args, "begin");
    if (typeof fields === "string") throw new Error(fields);
    if (this.ended) throw new Error("background.begin: the view has ended");
    if (this.running.size >= VIEW_BACKGROUND_MAX) {
      throw new Error(`background.begin: a view runs at most ${String(VIEW_BACKGROUND_MAX)} background activities at once; end one first`);
    }
    const { label = "", detail, estimate, progress } = fields;
    const handle = this.tracker.begin({
      workspace: this.workspace,
      plugin: this.plugin,
      label,
      ...(typeof detail === "string" ? { detail } : {}),
      ...(estimate ? { estimate } : {}),
      ...(typeof progress === "number" ? { progress } : {}),
    });
    this.made += 1;
    const id = `b${String(this.made)}`;
    this.running.set(id, handle);
    return { id };
  }

  private update(args: Record<string, unknown>): Record<string, never> {
    const handle = this.own(args.id, "update");
    const fields = backgroundFields(args, "update");
    if (typeof fields === "string") throw new Error(fields);
    handle.update(fields);
    return {};
  }

  /** Ending one that ended already is no error, as on the server. */
  private finish(args: Record<string, unknown>): Record<string, never> {
    const { id } = args;
    if (typeof id !== "string") throw new Error("background.end: `id` is the id background.begin answered");
    this.running.get(id)?.end();
    this.running.delete(id);
    return {};
  }

  private own(id: unknown, what: string): BackgroundHandle {
    const handle = typeof id === "string" ? this.running.get(id) : undefined;
    if (handle === undefined) throw new Error(`background.${what}: no such background activity of this view`);
    return handle;
  }
}
