// The right side of the Runner tab while several scripts are selected: how many, Start, Restart,
// Stop, Allow and Delete for those each applies to, and the scripts with their states. It takes the
// place of one script's head and log: that head's buttons act on one script, so under a selection
// of three they would not say which.

import { el, type ElementNode } from "@papote/plugin/view";
import { bulkLabels, type BulkActions } from "./menu.ts";
import type { Entry } from "./model.ts";
import { stateBadge } from "./rows.ts";
import { planOf } from "./selection.ts";
import type { Strings } from "./strings.ts";

export function summary(entries: readonly Entry[], busy: (name: string) => boolean, a: BulkActions, w: Strings, now: number): ElementNode {
  const plan = planOf(entries, busy);
  const words = bulkLabels(plan, true, w);
  const rows = entries.map((e) =>
    el("ui-row", { gap: 2, align: "center", justify: "between" }, [el("ui-text", {}, [e.name ?? w.t("invalid.unnamed")]), stateBadge(e, w, now)]),
  );
  return el("ui-stack", { gap: 3, pad: 4 }, [
    el("ui-row", { justify: "between", align: "center", wrap: true, gap: 2 }, [
      el("ui-heading", { level: 2 }, [w.plural("many.title", entries.length)]),
      el("ui-row", { gap: 2, align: "center", wrap: true }, [
        el("ui-button", { size: "small", icon: "play", disabled: plan.start.length === 0 }, [words.start], { press: () => a.start(plan.start) }),
        el("ui-button", { size: "small", icon: "rotate-cw", disabled: plan.live.length === 0 }, [words.restart], { press: () => a.restart(plan.live) }),
        el("ui-button", { size: "small", icon: "square", disabled: plan.live.length === 0 }, [words.stop], { press: () => a.stop(plan.live) }),
        // Only while a selected script needs the person's OK, as the menu's entry.
        ...(plan.allow.length > 0 ? [el("ui-button", { size: "small", icon: "lock" }, [words.allow], { press: () => a.allow(plan.allow) })] : []),
        el("ui-button", { size: "small", icon: "trash-2", tone: "danger", disabled: plan.remove.length === 0 }, [words.remove], { press: () => a.remove(plan.remove) }),
      ]),
    ]),
    el("ui-text", { size: "small", emphasis: "low" }, [w.t("many.hint")]),
    el("ui-stack", { gap: 1 }, rows),
  ]);
}
