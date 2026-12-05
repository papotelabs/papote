// Where a node's wand goes (wiki: Prepared conversations › The wand button). The shell adds the wand of
// a node naming a `menu` place at the end of that node; a `ui-row` or `ui-stack` inside it with
// `wandSlot` takes it instead, so the right-click covers a whole card while its wand sits in the
// card's tool row. Each `ui-stack`, `ui-row` and list row is a host, linked to the host it sits in;
// a slot claims the nearest host that names a place, and a claimed host draws no wand of its own.

import { createContext, createSignal, type Accessor } from "solid-js";
import { textOf } from "../../plugins/components";

export interface WandHost {
  /** The host this one sits in, within the same view. */
  parent: WandHost | undefined;
  /** Its node's `menu` and `menuContext` (a list row's, already cut to size). */
  menu: Accessor<unknown>;
  menuContext: Accessor<unknown>;
  /** A list row: its wand is out of the tab order and shows on hover. */
  inRow: Accessor<boolean>;
  /** Whether it names a `menu` place now (a slot passes over those that do not). */
  named: Accessor<boolean>;
  /** Whether a slot inside draws its wand: it then draws none of its own. */
  claimed: Accessor<boolean>;
  /** Takes the wand; answers the release. */
  claim: () => () => void;
}

/** The host a node is drawn in; undefined at a view's root (a lent view starts afresh). */
export const WandHostContext = createContext<WandHost | undefined>(undefined);

export interface HostOf {
  menu: Accessor<unknown>;
  menuContext: Accessor<unknown>;
  inRow?: Accessor<boolean>;
}

export function createWandHost(parent: WandHost | undefined, of: HostOf): WandHost {
  const [claims, setClaims] = createSignal(0);
  return {
    parent,
    menu: of.menu,
    menuContext: of.menuContext,
    inRow: of.inRow ?? (() => false),
    named: () => textOf(of.menu()) !== "",
    claimed: () => claims() > 0,
    claim: () => {
      setClaims((n) => n + 1);
      let released = false;
      return () => {
        if (released) return;
        released = true;
        setClaims((n) => n - 1);
      };
    },
  };
}

/** The nearest host from `from` upward that names a place; reactive on each one's `named`. */
export function namedHost(from: WandHost | undefined): WandHost | undefined {
  for (let h = from; h !== undefined; h = h.parent) if (h.named()) return h;
  return undefined;
}
