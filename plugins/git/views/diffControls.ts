// The controls in the header of one file's diff in the Git tab (gitTab.ts): which of the file's
// changes (staged or not), Unified | Split, and the whitespace option. A pure builder: the tab owns
// the choices and passes what to do with a new one.

import { el, type DiffLayout, type ElementNode } from "@papote/plugin/view";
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
  setSide(side: DiffSideName): void;
  setLayout(layout: DiffLayout): void;
  setWhitespace(option: WhitespaceName): void;
}

/** Which change, Unified | Split, and the whitespace option. */
export function diffControls(w: Words, c: DiffChoices): ElementNode[] {
  const controls: ElementNode[] = [];
  if (c.sides.length > 1) {
    const options = c.sides.map((s) => ({ value: s, label: w.t(`side.${s}`) }));
    controls.push(el("ui-segmented", { label: w.t("sideLabel"), value: c.side, options }, [], { change: ({ value }) => c.setSide(value as DiffSideName) }));
  }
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
