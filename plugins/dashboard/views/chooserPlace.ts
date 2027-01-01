// The chooser (views/chooser.ts) as the page holds it in its overlay place: built on an empty slot,
// and built again only when what it shows changed (the dashboard, the width, being full, the lent
// panels' list), so a `changed` event keeps its focus.

import type { ElementNode, MutationRecord } from "@papote/plugin/view";
import type { EmptySlot } from "../shared/layout.ts";
import type { DashboardData } from "../shared/types.ts";
import { chooser } from "./chooser.ts";
import type { Data } from "./data.ts";
import type { Choice } from "./model.ts";
import type { Words } from "./strings.ts";

/** What an open chooser was built from: rebuilt only when it changes. */
export interface ChooserState {
  slot: EmptySlot;
  anchor: string;
  inputs: string;
  list: Data["list"];
}

/** What the chooser needs of the page. */
export interface ChooserHost {
  words(): Words;
  readonly data: Data;
  narrow(): boolean;
  current(): DashboardData | null;
  /** The chooser the overlay place shows, if it shows one. */
  shown(): ChooserState | null;
  /** The records that put `node` in the overlay place, with what it was built from. */
  swap(node: ElementNode, state: ChooserState): MutationRecord[];
  add(at: string, slot: EmptySlot, c: Choice): void;
  close(): void;
  relist(): void;
}

export class ChooserPlace {
  private readonly host: ChooserHost;

  constructor(host: ChooserHost) {
    this.host = host;
  }

  /** The records that open the chooser on `slot`, anchored on the node `anchor`. */
  open(slot: EmptySlot, anchor: string): MutationRecord[] {
    const d = this.host.current();
    if (!d) return [];
    const { inputs, full } = this.inputs(d);
    const list = this.host.data.list;
    const node = chooser(this.host.words(), { slot, anchor, narrow: this.host.narrow(), list, full, relist: () => this.host.relist() }, (c) => this.host.add(d.id, slot, c), () => this.host.close());
    return this.host.swap(node, { slot, anchor, inputs, list });
  }

  /** The records that build the open chooser again, when what it shows changed. */
  refresh(): MutationRecord[] {
    const c = this.host.shown();
    const d = this.host.current();
    if (!c || !d) return [];
    if (this.inputs(d).inputs === c.inputs && this.host.data.list === c.list) return [];
    return this.open(c.slot, c.anchor);
  }

  private inputs(d: DashboardData): { inputs: string; full: number | null } {
    const max = this.host.data.limits.maxPanels;
    const full = d.panels.length >= max ? max : null;
    return { inputs: `${d.id}|${this.host.narrow()}|${full}`, full };
  }
}
