// The page's overlays, each built when opened and dropped when closed (wiki: Dashboard plugin ›
// Dashboards, › Todos, › Layout): the details dialog (name and icon), a confirmation (delete a
// dashboard, remove a panel holding what the person wrote), and a panel's size-and-place menu.

import { el, send, setText, text, type ElementNode } from "@papote/plugin/view";
import type { Height } from "../shared/layout.ts";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { HEIGHTS, ICONS, heightWord, widthWord } from "./model.ts";
import type { Words } from "./strings.ts";

/** The details dialog: `save` answers why not, or `null` once saved. */
export function detailsDialog(w: Words, d: DashboardData, save: (name: string, icon: string) => Promise<string | null>, close: () => void): ElementNode {
  let name = d.name;
  let icon = d.icon;
  const error = text("");
  const submit = async () => {
    if (name.trim() === "") {
      send(setText(error, w.t("nameEmpty")));
      return;
    }
    const why = await save(name.trim(), icon);
    if (why === null) close();
    else send(setText(error, why));
  };
  const known = ICONS.some((i) => i.name === d.icon);
  const options = [...(known ? [] : [{ value: d.icon, label: d.icon, icon: d.icon }]), ...ICONS.map((i) => ({ value: i.name, label: w.t(i.key), icon: i.name }))];
  return el("ui-dialog", { open: true, title: w.t("detailsTitle"), size: "small" }, [
    el("ui-stack", { gap: 3 }, [
      el("ui-text-field", { label: w.t("nameField"), value: d.name }, [], { input: (p) => { name = p.value; }, submit: () => void submit() }),
      el("ui-listbox", { label: w.t("iconField"), value: d.icon, options }, [], { change: (p) => { icon = p.value; } }),
      el("ui-text", { tone: "danger" }, [error]),
      el("ui-row", { gap: 2, justify: "end" }, [
        el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: close }),
        el("ui-button", { tone: "primary" }, [w.t("save")], { press: () => void submit() }),
      ]),
    ]),
  ], { close });
}

/** A yes-or-no question with a dangerous yes. */
export function confirmDialog(w: Words, title: string, body: string, yes: string, act: () => void, close: () => void): ElementNode {
  return el("ui-dialog", { open: true, title, size: "small" }, [
    el("ui-stack", { gap: 3 }, [
      el("ui-text", {}, [body]),
      el("ui-row", { gap: 2, justify: "end" }, [
        el("ui-button", { emphasis: "low" }, [w.t("cancel")], { press: close }),
        el("ui-button", { tone: "danger" }, [yes], {
          press: () => {
            close();
            act();
          },
        }),
      ]),
    ]),
  ], { close });
}

/** What the panel menu can do. */
export interface MenuActions {
  width(width: number): void;
  height(height: Height): void;
  step(step: -1 | 1): void;
  remove(): void;
  close(): void;
}

/**
 * The frame's pencil menu (wiki: › Layout): Width, Height, Move earlier, Move later, Remove; only
 * Remove for a panel not offered. `place`: the panel's place in the reading order, from 1, of `count`.
 */
export function panelMenu(
  w: Words,
  p: PanelData,
  where: { anchor: string } | { at: { x: number; y: number } },
  place: { at: number; count: number },
  removeOnly: boolean,
  act: MenuActions,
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
  items.push(el("ui-menu-item", { label: w.t("remove"), icon: "trash-2", danger: true }, [], { select: () => act.remove() }));
  return el("ui-menu", { open: true, label: w.t("menuLabel", { title: p.title }), ...where }, items, { close: () => act.close() });
}
