// The page's overlays, each built when opened and dropped when closed (wiki: Dashboard plugin ›
// Dashboards, › Todos, › Layout): the details dialog (name and icon), a confirmation (delete a
// dashboard, remove a panel holding what the person wrote), and a panel's size-and-place menu.

import { el, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Height } from "../shared/layout.ts";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { HEIGHTS, ICON_WORDS, heightWord, widthWord } from "./model.ts";
import type { Words } from "./strings.ts";

/** The details dialog: `save` answers why not, or `null` once saved. */
export function detailsDialog(w: Words, d: DashboardData, save: (name: string, icon: string) => Promise<string | null>, close: () => void): ElementNode {
  let name = d.name;
  let icon = d.icon;
  // The dialog's own error line: set when a try is refused, cleared on the next one.
  let dialog: ElementNode<"ui-form-dialog"> | null = null;
  const say = (message: string | null) => {
    if (dialog) send(setProp(dialog, "error", message));
  };
  const submit = async () => {
    if (name.trim() === "") {
      say(w.t("nameEmpty"));
      return;
    }
    const why = await save(name.trim(), icon);
    if (why === null) close();
    else say(why);
  };
  const labels = Object.fromEntries(Object.entries(ICON_WORDS).map(([name, key]) => [name, w.t(key)]));
  dialog = el(
    "ui-form-dialog",
    { open: true, title: w.t("detailsTitle"), size: "small", submitLabel: w.t("save"), cancelLabel: w.t("cancel") },
    [
      el("ui-stack", { gap: 3 }, [
        el("ui-text-field", { label: w.t("nameField"), value: d.name }, [], { input: (p) => { name = p.value; } }),
        el("ui-icon-picker", { label: w.t("iconField"), value: d.icon, labels }, [], { change: (p) => { icon = p.value; } }),
      ]),
    ],
    { submit: () => void submit(), close },
  );
  return dialog;
}

/** A yes-or-no question with a dangerous yes. */
export function confirmDialog(w: Words, title: string, body: string, yes: string, act: () => void, close: () => void): ElementNode {
  return el(
    "ui-confirm",
    { open: true, title, text: body, confirmLabel: yes, cancelLabel: w.t("cancel"), tone: "danger" },
    [],
    {
      confirm: () => {
        close();
        act();
      },
      close,
    },
  );
}

/** What the panel menu can do. */
export interface MenuActions {
  width(width: number): void;
  height(height: Height): void;
  step(step: -1 | 1): void;
  /** Moves the panel to another dashboard, by its id. */
  transfer(to: string): void;
  remove(): void;
  /** Turn off on this computer, for an automated note approved here; `null`: not offered. */
  turnOff?: (() => void) | null;
  close(): void;
}

/** A dashboard a panel can be moved to: `full` when it holds the most panels it may. */
export interface MoveTarget {
  id: string;
  name: string;
  icon: string;
  full: boolean;
}

/**
 * The frame's pencil menu, and its right click (wiki: › Layout): Width, Height, Move earlier, Move
 * later, Move to dashboard › (the others, when there are), Remove; Move to dashboard and Remove for
 * a panel not offered. `place`: the panel's place in the reading order, from 1, of `count`.
 */
export function panelMenu(
  w: Words,
  p: PanelData,
  where: { anchor: string } | { at: { x: number; y: number } },
  place: { at: number; count: number },
  removeOnly: boolean,
  act: MenuActions,
  targets: readonly MoveTarget[] = [],
): ElementNode {
  const items: ElementNode[] = [];
  if (!removeOnly) {
    for (const width of [1, 2, 3, 4]) {
      items.push(el("ui-menu-item", { label: w.t("menuWidth", { size: widthWord(w, width) }), checked: p.width === width }, [], { select: () => act.width(width) }));
    }
    items.push(el("ui-divider"));
    for (const height of HEIGHTS) {
      items.push(el("ui-menu-item", { label: w.t("menuHeight", { size: heightWord(w, height) }), checked: p.height === height }, [], { select: () => act.height(height) }));
    }
    items.push(
      el("ui-divider"),
      el("ui-menu-item", { label: w.t("moveEarlier"), icon: "arrow-left", disabled: place.at <= 1 }, [], { select: () => act.step(-1) }),
      el("ui-menu-item", { label: w.t("moveLater"), icon: "arrow-right", disabled: place.at >= place.count }, [], { select: () => act.step(1) }),
      el("ui-divider"),
    );
  }
  if (targets.length > 0) {
    const others = targets.map((t) =>
      el("ui-menu-item", { label: t.full ? w.t("moveToFull", { name: t.name }) : t.name, icon: t.icon, disabled: t.full }, [], { select: () => act.transfer(t.id) }),
    );
    items.push(el("ui-menu-item", { label: w.t("moveTo"), icon: "arrow-right-left" }, others), el("ui-divider"));
  }
  const turnOff = act.turnOff;
  if (turnOff) {
    // The revoke is sent in this press, before the menu closes.
    const select = () => {
      turnOff();
      act.close();
    };
    items.push(el("ui-menu-item", { label: w.t("turnOff"), icon: "eye-off" }, [], { select }), el("ui-divider"));
  }
  items.push(el("ui-menu-item", { label: w.t("remove"), icon: "trash-2", danger: true }, [], { select: () => act.remove() }));
  return el("ui-menu", { open: true, label: w.t("menuLabel", { title: p.title }), ...where }, items, { close: () => act.close() });
}
