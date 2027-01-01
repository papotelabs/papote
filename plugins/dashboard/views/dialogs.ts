// The page's overlays, each built when opened and dropped when closed (wiki: Dashboard plugin ›
// Dashboards, › Todos, › Layout): the details dialog (name and icon), a confirmation (delete a
// dashboard, remove a panel holding what the person wrote), and a panel's size-and-place menu.

import { el, send, setProp, type ElementNode } from "@papote/plugin/view";
import type { Height } from "../shared/layout.ts";
import { OWN, type DashboardData, type PanelData } from "../shared/types.ts";
import { HEIGHTS, ICON_WORDS, heightWord, widthWord } from "./model.ts";
import type { Words } from "./strings.ts";

/**
 * The details dialog. An empty name is said under its field, until typed in. `save` answers `null`
 * once saved (the dialog closes), else why not, shown as the dialog's `error`: never a toast, which
 * would be behind the dialog. `shown`: whether the dialog is still the one open when `save` ends.
 * `start`: what the fields open with (a draft left open); `changed` hears each change of them.
 */
export function detailsDialog(
  w: Words, d: DashboardData, save: (name: string, icon: string) => Promise<string | null>, close: () => void, shown: () => boolean,
  start: { name: string; icon: string } = d, changed: (name: string, icon: string) => void = () => undefined,
): ElementNode {
  let name = start.name;
  let icon = start.icon;
  let flagged = false;
  const flag = (error: string | null) => {
    flagged = error !== null;
    send(setProp(field, "error", error));
  };
  const field: ElementNode<"ui-text-field"> = el("ui-text-field", { label: w.t("nameField"), value: name, autoFocus: true }, [], {
    input: (p) => {
      name = p.value;
      changed(name, icon);
      if (flagged) flag(null);
    },
  });
  const submit = async () => {
    if (name.trim() === "") return flag(w.t("nameEmpty"));
    send(setProp(dialog, "busy", true), setProp(dialog, "error", null));
    const why = await save(name.trim(), icon);
    if (why === null) close();
    else if (shown()) send(setProp(dialog, "busy", false), setProp(dialog, "error", why));
  };
  const labels = Object.fromEntries(Object.entries(ICON_WORDS).map(([name, key]) => [name, w.t(key)]));
  const dialog: ElementNode<"ui-form-dialog"> = el(
    "ui-form-dialog",
    { open: true, title: w.t("detailsTitle"), size: "small", submitLabel: w.t("save"), cancelLabel: w.t("cancel"), tone: "primary" },
    [el("ui-stack", { gap: 3 }, [field, el("ui-icon-picker", { label: w.t("iconField"), value: icon, labels }, [], { change: (p) => { icon = p.value; changed(name, icon); } })])],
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
  /** Have an agent write it…, for a hand-written Note: opens its form; `null`: not offered. */
  automate?: (() => void) | null;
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
 * The frame's ⋯ menu, and its right click (wiki: › Layout): "From {plugin}" over a lent panel's
 * (`from`), then Width › and Height › (the size set checked), Move earlier, Move later, Move to
 * dashboard › (the others, when there are), what its kind adds, Remove; Move to dashboard and
 * Remove for a panel not offered. `place`: the panel's place in the reading order, from 1, of `count`.
 */
export function panelMenu(
  w: Words,
  p: PanelData,
  where: { anchor: string } | { at: { x: number; y: number } },
  place: { at: number; count: number },
  removeOnly: boolean,
  act: MenuActions,
  targets: readonly MoveTarget[] = [],
  from: string | null = null,
): ElementNode {
  const items: ElementNode[] = from === null ? [] : [el("ui-menu-heading", { label: w.t("menuFrom", { plugin: from }) })];
  if (!removeOnly) {
    const widths = [1, 2, 3, 4].map((width) => el("ui-menu-item", { label: widthWord(w, width), checked: p.width === width }, [], { select: () => act.width(width) }));
    // One row cuts what the Dashboard's own panels draw (Spend's tiles): offered only where it is set.
    const heights = HEIGHTS.filter((height) => height !== 1 || p.plugin !== OWN || p.height === 1).map((height) =>
      el("ui-menu-item", { label: heightWord(w, height), checked: p.height === height }, [], { select: () => act.height(height) }),
    );
    items.push(
      el("ui-menu-item", { label: w.t("menuWidth") }, widths),
      el("ui-menu-item", { label: w.t("menuHeight") }, heights),
      el("ui-divider"),
      el("ui-menu-item", { label: w.t("moveEarlier"), icon: "arrow-left", disabled: place.at <= 1 }, [], { select: () => act.step(-1) }),
      el("ui-menu-item", { label: w.t("moveLater"), icon: "arrow-right", disabled: place.at >= place.count }, [], { select: () => act.step(1) }),
    );
  }
  if (targets.length > 0) {
    const others = targets.map((t) =>
      el("ui-menu-item", { label: t.full ? w.t("moveToFull", { name: t.name }) : t.name, icon: t.icon, disabled: t.full }, [], { select: () => act.transfer(t.id) }),
    );
    items.push(el("ui-menu-item", { label: w.t("moveTo"), icon: "arrow-right-left" }, others));
  }
  if (!removeOnly || targets.length > 0) items.push(el("ui-divider"));
  // Each closes the menu itself: the revoke is sent in this press, and the form opens once it is gone.
  for (const [own, label, icon] of [[act.automate, "automate", "bot"], [act.turnOff, "turnOff", "eye-off"]] as const) {
    if (!own) continue;
    const select = () => {
      own();
      act.close();
    };
    items.push(el("ui-menu-item", { label: w.t(label), icon }, [], { select }), el("ui-divider"));
  }
  items.push(el("ui-menu-item", { label: w.t("remove"), icon: "trash-2", danger: true }, [], { select: () => act.remove() }));
  return el("ui-menu", { open: true, label: w.t("panelActions", { title: p.title }), ...where }, items, { close: () => act.close() });
}
