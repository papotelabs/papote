// The right-click menu of the script list (wiki: Remote rendering, Menus, keys and focus), drawn
// by this view as a `ui-menu` at the point of the list's `contextmenu`: the view's own, not a
// `shell.menu` place, because its entries are disabled by each script's state, act on the whole
// selection, and go through the tab's own calls, which alone act for the person. It offers what
// the tab's buttons do, for one script or for the selection; an entry that does not apply is
// greyed, not hidden. One script that needs the person's OK is opened where its exact command is
// shown (Review and allow…); several are allowed at once from here, without that look at each
// command (decided 2026-12-09, Person), an entry shown only when the selection holds one to allow.

import { el, type ElementNode } from "@papote/plugin/view";
import type { Entry } from "./model.ts";
import { planOf, type Named, type Plan } from "./selection.ts";
import type { Strings } from "./strings.ts";

/** What acts on several scripts at once: the menu's entries and the selection's buttons. */
export interface BulkActions {
  start(entries: Plan["start"]): void;
  stop(entries: Plan["live"]): void;
  restart(entries: Plan["live"]): void;
  /** Records the person's OK of each, as shown in the list: no look at each command first. */
  allow(entries: Plan["allow"]): void;
  /** Asks first, as Delete does everywhere. */
  remove(entries: Plan["remove"]): void;
}

export interface MenuActions extends BulkActions {
  /** Shows the script on the right, as Enter does. */
  open(name: string): void;
  edit(entry: Named): void;
  newScript(): void;
  close(): void;
}

/** The words of Start, Stop, Restart, Allow and Delete for `plan`: the count they act on when `many`. */
export function bulkLabels(plan: Plan, many: boolean, w: Strings): { start: string; stop: string; restart: string; allow: string; remove: string } {
  const live = plan.live.length;
  return {
    allow: many && plan.allow.length > 0 ? w.plural("menu.allow", plan.allow.length) : w.t("allow"),
    start: many && plan.start.length > 0 ? w.plural("menu.start", plan.start.length) : w.t("start"),
    stop: many && live > 0 ? w.plural("menu.stop", live) : w.t("stop"),
    restart: many && live > 0 ? w.plural("menu.restart", live) : w.t("restart"),
    remove: many && plan.remove.length > 0 ? w.plural("menu.deleteMany", plan.remove.length) : w.t("menu.delete"),
  };
}

/**
 * The menu of `targets` at `at`: one script's, the selection's, or the list's own (no target: New
 * script). Choosing an entry closes the menu, then acts.
 */
export function scriptMenu(targets: readonly Entry[], at: { x: number; y: number }, busy: (name: string) => boolean, a: MenuActions, w: Strings): ElementNode {
  const { item, menu } = menuOf(at, a);
  if (targets.length === 0) return menu(w.t("scripts"), [item(w.t("newScript"), "plus", () => a.newScript())]);

  const plan = planOf(targets, busy);
  const many = targets.length > 1;
  const words = bulkLabels(plan, many, w);
  /** The one script, when it has a name and nothing is under way for it. */
  const one = many ? undefined : plan.remove[0];
  const first = targets[0];
  const label = many ? w.plural("menu.ofMany", targets.length) : w.t("menu.of", { name: first?.name ?? w.t("invalid.unnamed") });
  return menu(label, [
    item(w.t("menu.open"), "panel-right", one ? () => a.open(one.name) : null, { keys: "Enter" }),
    item(words.start, "play", when(plan.start.length > 0, () => a.start(plan.start))),
    item(words.restart, "rotate-cw", when(plan.live.length > 0, () => a.restart(plan.live))),
    item(words.stop, "square", when(plan.live.length > 0, () => a.stop(plan.live))),
    el("ui-divider", {}),
    ...reviewItems(one, many ? plan.allow : [], words.allow, a, w, item),
    item(w.t("edit"), "pencil", one ? () => a.edit(one) : null),
    el("ui-divider", {}),
    item(words.remove, "trash-2", when(plan.remove.length > 0, () => a.remove(plan.remove)), { danger: true, keys: "Delete" }),
  ]);
}

type ItemOf = (label: string, icon: string, act: (() => void) | null, more?: { danger?: boolean; keys?: string }) => ElementNode;

/** `act` when `allowed`, else null (a greyed entry). */
function when(allowed: boolean, act: () => void): (() => void) | null {
  return allowed ? act : null;
}

/** A menu at `at`; choosing an entry closes it, then acts. */
function menuOf(at: { x: number; y: number }, a: MenuActions): { item: ItemOf; menu: (label: string, items: ElementNode[]) => ElementNode } {
  /** An entry; `act` null greys it. */
  const item: ItemOf = (label, icon, act, more = {}) =>
    el("ui-menu-item", { label, icon, disabled: act === null, ...more }, [], {
      select: () => {
        a.close();
        act?.();
      },
    });
  const menu = (label: string, items: ElementNode[]) => el("ui-menu", { open: true, at, label }, items, { close: () => a.close() });
  return { item, menu };
}

/** The entries that only some selections have: Review (one script that needs approval) and Allow (several, some not allowed). */
function reviewItems(one: Entry | undefined, allow: Plan["allow"], allowLabel: string, a: MenuActions, w: Strings, item: ItemOf): ElementNode[] {
  const out: ElementNode[] = [];
  if (one?.valid && one.needsOk) out.push(item(w.t("menu.review"), "lock", () => a.open(one.name)));
  if (allow.length > 0) out.push(item(allowLabel, "lock", () => a.allow(allow)));
  return out;
}
