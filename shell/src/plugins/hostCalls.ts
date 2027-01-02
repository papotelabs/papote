// The calls a view makes to Papote itself, not to its plugin's backend. They go over the view's
// ordinary `call` message, under a handler name no backend can have (a backend handler is letters,
// digits, `_` and `.`: the `papote:` prefix cannot clash), so the worker contract does not change.
//
//   papote:watch   { id, paths }  tell me when these paths of my granted folders change (`fs.watch`)
//   papote:unwatch { id }         stop that watch (`fs.unwatch`)
//   papote:reveal  { path }       show this folder in the file manager (`plugin.reveal`)
//   papote:background.begin, .update, .end   the view's activities in the status bar's tray (viewBackground.ts)
//   papote:phone.pairing, .enable, .disable  the server's phone pairing; needs `permissions.host: ["pairing"]`
//
// The server is the authority on each: `fs.watch` places every path in the plugin's granted
// folders (the file roots of its grant, links refused), `plugin.reveal` needs
// `permissions.host: ["reveal"]` in the recorded grant and `phone.*` needs `["pairing"]`. This module only shapes the arguments and
// keeps one view's watches apart from another's, ending them with the view.
//
// A change arrives as the view event `fs.changed` `{ id, paths }`, with the `id` the answer of
// `papote:watch` gave (the view's own id behind a prefix for this view), which the SDK's `watch`
// helper matches.

import type { FsUnwatchParams } from "@bindings/FsUnwatchParams";
import type { FsWatchParams } from "@bindings/FsWatchParams";
import type { PhoneParams } from "@bindings/PhoneParams";
import type { PluginRevealParams } from "@bindings/PluginRevealParams";
import type { PluginRevealResult } from "@bindings/PluginRevealResult";
import type { BackgroundTracker } from "../api/backgroundTracker";
import { ViewBackground } from "./viewBackground";

/** The server methods `papote:phone.*` reaches (the pairing QR that signs a phone in). */
export type PhoneMethod = "phone.pairing" | "phone.enable" | "phone.disable";

/** The prefix of a handler name that is for Papote, not for the plugin's backend. */
export const HOST_PREFIX = "papote:";

/** What the shell asks of the server for a view's host calls. */
export interface HostPorts {
  watch(params: FsWatchParams): Promise<unknown>;
  unwatch(params: FsUnwatchParams): Promise<unknown>;
  reveal(params: PluginRevealParams): Promise<PluginRevealResult>;
  /** The server's phone pairing (`phone.pairing`, `phone.enable`, `phone.disable`) for a workspace's plugin; the server refuses one without the `pairing` grant. */
  phone?(method: PhoneMethod, params: PhoneParams): Promise<unknown>;
  /**
   * Whether the server is on another machine than the person's screen. `papote:reveal` then
   * refuses: the server would open its own file manager, on a machine the person is not at.
   * Absent: the server is local.
   */
  remote?: () => boolean;
}

/** The watch id a view names: what `fs.watch` takes as the view's own part. */
const OWN_ID = /^[A-Za-z0-9_.-]{1,48}$/;

let views = 0;

/** One view's host calls: its watches are its own, and end with it. */
export class HostCalls {
  private readonly prefix = `v${String(++views)}.`;
  private readonly watching = new Set<string>();
  /** The view ended: a watch the server grants after this is ended at once. */
  private ended = false;

  /** The view's background activities; null where the shell gave no tracker (they are then refused). */
  private readonly background: ViewBackground | null;

  constructor(
    private readonly ports: HostPorts,
    private readonly workspace: string,
    private readonly plugin: string,
    tracker: Pick<BackgroundTracker, "begin"> | null = null,
  ) {
    this.background = tracker === null ? null : new ViewBackground(tracker, workspace, plugin);
  }

  /** Whether `handler` is a host call (and not for the backend). */
  static handles(handler: string): boolean {
    return handler.startsWith(HOST_PREFIX);
  }

  /** Does the host call `handler` with `args`; rejects with the reason when the arguments are wrong or the server refuses. */
  async call(handler: string, args: Record<string, unknown>): Promise<unknown> {
    if (this.background !== null && ViewBackground.handles(handler)) return this.background.call(handler, args);
    switch (handler) {
      case `${HOST_PREFIX}watch`:
        return this.watch(args);
      case `${HOST_PREFIX}unwatch`:
        return this.unwatch(args);
      case `${HOST_PREFIX}reveal`:
        return this.reveal(args);
      case `${HOST_PREFIX}phone.pairing`:
        return this.phone("phone.pairing");
      case `${HOST_PREFIX}phone.enable`:
        return this.phone("phone.enable");
      case `${HOST_PREFIX}phone.disable`:
        return this.phone("phone.disable");
      default:
        throw new Error(`unknown host call ${handler}`);
    }
  }

  /** The phone pairing's state, as the server answers it (it refuses a plugin without the `pairing` grant). */
  private async phone(method: PhoneMethod): Promise<unknown> {
    if (this.ports.phone === undefined) throw new Error(`papote:${method}: not available here`);
    return this.ports.phone(method, { workspace: this.workspace, plugin: this.plugin });
  }

  /** The view ended: its watches and its background activities end. */
  end(): void {
    this.ended = true;
    this.background?.end();
    for (const id of this.watching) this.stopWatch(id);
    this.watching.clear();
  }

  private stopWatch(id: string): void {
    this.ports.unwatch({ workspace: this.workspace, plugin: this.plugin, id }).catch(() => undefined);
  }

  private async watch(args: Record<string, unknown>): Promise<{ id: string }> {
    const { id, paths } = args;
    if (typeof id !== "string" || !OWN_ID.test(id)) throw new Error("papote:watch: `id` is 1 to 48 letters, digits, `_`, `.` or `-`");
    if (!Array.isArray(paths) || !paths.every((p): p is string => typeof p === "string")) throw new Error("papote:watch: `paths` is a list of paths");
    const full = this.prefix + id;
    await this.ports.watch({ workspace: this.workspace, plugin: this.plugin, id: full, paths });
    if (this.ended) {
      // The view went while the server set the watch up: nothing will end it later.
      this.stopWatch(full);
      throw new Error("papote:watch: the view has ended");
    }
    this.watching.add(full);
    return { id: full };
  }

  private async unwatch(args: Record<string, unknown>): Promise<Record<string, never>> {
    const { id } = args;
    if (typeof id !== "string" || !OWN_ID.test(id)) throw new Error("papote:unwatch: `id` is the id given to papote:watch");
    const full = this.prefix + id;
    this.watching.delete(full);
    await this.ports.unwatch({ workspace: this.workspace, plugin: this.plugin, id: full });
    return {};
  }

  private async reveal(args: Record<string, unknown>): Promise<{ opened: string }> {
    const { path } = args;
    if (typeof path !== "string" || path === "") throw new Error("papote:reveal: `path` is an absolute path");
    if (this.ports.remote?.() === true) throw new Error("papote:reveal: not available, the backend runs on another machine");
    const answer = await this.ports.reveal({ workspace: this.workspace, plugin: this.plugin, path });
    return { opened: answer.opened };
  }
}
