// The right side of the Runner tab while several scripts are selected: how many, Start, Restart,
// Stop, Allow and Delete for those each applies to, and the scripts with their states. It takes the
// place of one script's head and log: that head's buttons act on one script, so under a selection
// of three they would not say which.

import { el, type ElementNode, type ToolbarItem } from "@papote/plugin/view";
import { bulkLabels, type BulkActions } from "./menu.ts";
import type { Entry } from "./model.ts";
import { stateBadge } from "./rows.ts";
import { planOf } from "./selection.ts";
import type { Strings } from "./strings.ts";

/** The selection's page: its header (the count, the actions), then `notes`, then the scripts. */
export function summary(entries: readonly Entry[], busy: (name: string) => boolean, a: BulkActions, w: Strings, now: number, notes: ElementNode[] = []): ElementNode {
  const plan = planOf(entries, busy);
  const words = bulkLabels(plan, true, w);
  // A script an agent runs in its worktree says so beside its name.
  const named = (e: Entry) => {
    const name = el("ui-text", {}, [e.name ?? w.t("invalid.unnamed")]);
    if (!e.valid || !e.worktree) return name;
    return el("ui-row", { gap: 1, align: "center" }, [name, el("ui-badge", { icon: "git-branch" }, [w.t("worktree.flag")])]);
  };
  const rows = entries.map((e) => el("ui-row", { gap: 2, align: "center", justify: "between" }, [named(e), stateBadge(e, w, now)]));
  const items: ToolbarItem[] = [
    { key: "start", label: words.start, icon: "play", disabled: plan.start.length === 0 },
    { key: "restart", label: words.restart, icon: "rotate-cw", disabled: plan.live.length === 0, show: "auto" },
    { key: "stop", label: words.stop, icon: "square", disabled: plan.live.length === 0, show: "auto" },
    // Only while a selected script needs the person's OK, as the menu's entry.
    ...(plan.allow.length > 0 ? [{ key: "allow", label: words.allow, icon: "lock", show: "auto" as const }] : []),
    { key: "remove", label: words.remove, icon: "trash-2", danger: true, disabled: plan.remove.length === 0, show: "auto" },
  ];
  const act: Record<string, () => void> = {
    start: () => a.start(plan.start),
    restart: () => a.restart(plan.live),
    stop: () => a.stop(plan.live),
    allow: () => a.allow(plan.allow),
    remove: () => a.remove(plan.remove),
  };
  const head = el("ui-page-header", { title: w.plural("many.title", entries.length), meta: w.t("many.hint") }, [
    el("ui-page-toolbar", { label: w.t("actions.many"), overflowLabel: w.t("moreActions"), items }, [], { press: ({ key }) => act[key]?.() }),
  ]);
  return el("ui-stack", { gap: 0 }, [head, ...notes, el("ui-stack", { gap: 1, pad: 4 }, rows)]);
}
