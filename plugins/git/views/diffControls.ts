// The controls in the header of one file's diff in the Git tab (gitTab.ts): which of the file's
// changes (staged or not), Unified | Split, and the whitespace option. A pure builder: the tab owns
// the choices and passes what to do with a new one. At compact size the header keeps only which
// change: Unified | Split and the whitespace options are in the ⋯ menu (the diff Unified until
// Split is picked there, model.ts `shownLayout`), so the header takes at most one row under the
// title (QA: at 400 px the stacked controls left the diff a strip).

import { el, setProp, type DiffLayout, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import type { DiffSideName } from "../shared/types.ts";
import { WHITESPACE, isWhitespace, type WhitespaceName } from "./model.ts";
import type { Words } from "./strings.ts";

/** What the controls show, and what to do with a choice. */
export interface DiffChoices {
  /** The file's changes; the side picker shows only when there are two or more. */
  sides: DiffSideName[];
  side: DiffSideName;
  layout: DiffLayout;
  whitespace: string;
  /** The view is at compact size: no layout control, the layouts and the whitespace options in the menu (`layoutItems`, `whitespaceItems`). */
  compact: boolean;
  setSide(side: DiffSideName): void;
  setLayout(layout: DiffLayout): void;
  setWhitespace(option: WhitespaceName): void;
}

/** Which change, Unified | Split, and the whitespace option. */
export function diffControls(w: Words, c: DiffChoices): ElementNode[] {
  const controls: ElementNode[] = [];
  if (c.sides.length > 1) {
    const options = c.sides.map((s) => ({ value: s, label: w.t(`side.${s}`) }));
    controls.push(el("ui-segmented", { label: w.t("sideLabel"), collapse: true, value: c.side, options }, [], { change: ({ value }) => c.setSide(value as DiffSideName) }));
  }
  if (c.compact) return controls;
  const layouts = [{ value: "inline", label: w.t("unified") }, { value: "split", label: w.t("split") }];
  controls.push(el("ui-segmented", { label: w.t("layout"), collapse: true, value: c.layout, options: layouts }, [], { change: ({ value }) => c.setLayout(value === "inline" ? "inline" : "split") }));
  const options = WHITESPACE.map((v) => ({ value: v, label: w.t(`ws.${v}`) }));
  controls.push(
    el("ui-select", { label: w.t("whitespace"), value: c.whitespace, options }, [], {
      change: ({ value }) => {
        if (isWhitespace(value)) c.setWhitespace(value);
      },
    }),
  );
  return controls;
}

const WS_KEY = "ws:";
const LAYOUT_KEY = "layout:";

/** At compact size, Unified and Split as the ⋯ menu's entries, the one shown pressed. */
export function layoutItems(w: Words, shown: DiffLayout): ToolbarItem[] {
  return (["inline", "split"] as const).map((v, i) => ({ key: `${LAYOUT_KEY}${v}`, label: `${w.t("layout")}: ${w.t(v === "inline" ? "unified" : "split")}`, pressed: v === shown, show: "menu" as const, separator: i === 0 }));
}

/** The layout a menu entry of `layoutItems` names; null for any other key. */
export function layoutOf(key: string): DiffLayout | null {
  if (key === `${LAYOUT_KEY}inline`) return "inline";
  return key === `${LAYOUT_KEY}split` ? "split" : null;
}

/** The records that press, among the ⋯ entries of `head`'s toolbar that `of` names, the one of `value`; none when it has none. */
export function repress(head: ElementNode | null, of: (key: string) => string | null, value: string): MutationRecord[] {
  const bar = head?.children.find((c): c is ElementNode<"ui-page-toolbar"> => c.kind === "element" && c.tag === "ui-page-toolbar");
  const items = (bar?.props.items ?? []) as ToolbarItem[];
  if (bar === undefined || !items.some((i) => of(i.key) !== null)) return [];
  const next = items.map((i) => (of(i.key) === null ? i : { ...i, pressed: of(i.key) === value }));
  bar.props.items = next;
  return [setProp(bar, "items", next)];
}

/** At compact size, the whitespace options as the ⋯ menu's entries, the one chosen pressed. */
export function whitespaceItems(w: Words, chosen: string): ToolbarItem[] {
  return WHITESPACE.map((v, i) => ({ key: `${WS_KEY}${v}`, label: `${w.t("whitespace")}: ${w.t(`ws.${v}`)}`, pressed: v === chosen, show: "menu" as const, separator: i === 0 }));
}

/** The option a menu entry of `whitespaceItems` names; null for any other key. */
export function whitespaceOf(key: string): WhitespaceName | null {
  const v = key.startsWith(WS_KEY) ? key.slice(WS_KEY.length) : "";
  return isWhitespace(v) ? v : null;
}
