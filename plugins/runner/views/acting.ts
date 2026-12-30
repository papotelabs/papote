// The Runner tab's actions on scripts (Start, Stop, Restart, Allow, Delete), on one script or on
// several one after the other, their buttons off meanwhile, then the list read again so what
// changed shows. What failed is told in one danger toast per action (failures.ts `tellFailures`;
// wiki: UX guidelines › Interaction, Failures in plugin views), never in the layout: each script's
// line in the backend's words, by its reason when the tab knows it (errors.ts). Retry repeats the
// action on the scripts it failed for, unless trying again cannot help (a script that needs the
// person's OK, or is gone) or the action is one never repeated unseen: an Allow or a Delete, whose
// script may have changed since the person chose it.

import { reasonOf, why } from "./errors.ts";
import { TOAST, tellFailures } from "./failures.ts";
import type { Strings } from "./strings.ts";

/** An action of the tab: its failure's words are `failed.<kind>`. */
export type ActKind = "start" | "stop" | "restart" | "allow" | "delete";

/** A refusal that is the file's, not the script's: the next script would meet it too. */
const FILE_REASONS: ReadonlySet<string | null> = new Set(["changed", "unreadable"]);
/** Refusals trying again does not mend: the script needs the person's OK, or is gone. */
const FINAL_REASONS: ReadonlySet<string | null> = new Set(["needs-ok", "unknown"]);
/** Actions Retry never repeats: the file may have changed since the person chose them. */
const ONCE: ReadonlySet<ActKind> = new Set(["allow", "delete"]);

export interface ActHooks {
  words(): Strings;
  /** The scripts acted on, by key: their buttons are off meanwhile. */
  busy: Set<string>;
  keyOf(name: string): string;
  render(): void;
  /** Reads the list again and waits for the redraw. */
  load(): Promise<void>;
  /** The one script acted on needs the person's OK: it is shown, with its Allow. */
  needsOk(name: string): void;
}

/** What runs an action `kind` of `work` on each of `items`. */
export type Act = <T extends { name: string }>(items: readonly T[], kind: ActKind, work: (item: T) => Promise<void>) => Promise<void>;

export function actor(h: ActHooks): Act {
  const act: Act = async (items, kind, work) => {
    for (const { name } of items) h.busy.add(h.keyOf(name));
    h.render();
    const failures: string[] = [];
    const failed: typeof items[number][] = [];
    let mendable = !ONCE.has(kind);
    for (const item of items) {
      try {
        await work(item);
      } catch (e) {
        const reason = reasonOf(e);
        failures.push(h.words().t(`failed.${kind}`, { name: item.name, reason: why(e, h.words()) }));
        failed.push(item);
        if (FINAL_REASONS.has(reason)) mendable = false;
        if (items.length === 1 && reason === "needs-ok") h.needsOk(item.name);
        if (FILE_REASONS.has(reason)) break;
      }
    }
    for (const { name } of items) h.busy.delete(h.keyOf(name));
    await h.load();
    tellFailures(h.words(), `${TOAST.act}-${kind}`, failures, mendable ? () => void act(failed, kind, work) : undefined);
  };
  return act;
}
