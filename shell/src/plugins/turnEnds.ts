// Which running views listen to the ends of turns (`onTurnEnd`), per workspace, so a `turn.ended`
// reaches only those of its own workspace that asked (`watch-turns`), and no other view is woken.
// While a workspace has a listener, its topic is held (`hold`): the server sends `turn.ended` only to
// the connections watching `workspace/<slug>`. Nothing is kept for a view that starts listening later.

import type { TurnEndedParams } from "@bindings/TurnEndedParams";
import type { TurnEnd } from "@papote/plugin";

/** Hears one turn end of its workspace. */
export type TurnEndListener = (end: TurnEnd) => void;

export class TurnEnds {
  private readonly listeners = new Map<string, Set<TurnEndListener>>();
  private readonly holds = new Map<string, () => void>();

  /** `hold(workspace)` keeps the workspace watched until what it answers is called. */
  constructor(private readonly hold: (workspace: string) => () => void) {}

  /** Lists `listener` for `workspace`'s turn ends; call what it answers to stop. */
  add(workspace: string, listener: TurnEndListener): () => void {
    let set = this.listeners.get(workspace);
    if (!set) {
      set = new Set();
      this.listeners.set(workspace, set);
      this.holds.set(workspace, this.hold(workspace));
    }
    set.add(listener);
    const held = set;
    let listed = true;
    return () => {
      if (!listed) return;
      listed = false;
      held.delete(listener);
      if (held.size > 0 || this.listeners.get(workspace) !== held) return;
      this.listeners.delete(workspace);
      this.holds.get(workspace)?.();
      this.holds.delete(workspace);
    };
  }

  /** Hands a `turn.ended` to the listeners of its workspace. */
  deliver(ended: TurnEndedParams): void {
    const set = this.listeners.get(ended.workspace);
    if (!set) return;
    const end: TurnEnd = { conversation: ended.conversation, outcome: ended.outcome };
    // A copy: a listener may stop while it hears.
    for (const listener of new Set(set)) listener({ ...end });
  }

  /** How many listeners `workspace` has (tests). */
  count(workspace: string): number {
    return this.listeners.get(workspace)?.size ?? 0;
  }
}
