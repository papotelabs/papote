// The strip of sessions (wiki: Terminal plugin, The Terminal tab; the mockup's `.tm-tabs`): one
// `ui-tab` per session, the profile's icon, the name and the state mark, and a ✕. A tab's node is
// kept while its session keeps its place relative to the others, and its props are set when they
// change, so the focus stays on it; the fewest nodes that must move are drawn anew (a removed node
// cannot be inserted again). The strip is `reorderable`: a drag, or Ctrl+Shift+← → on a tab, sends
// `reorder { key, to }`, applied by the tab (the strip never reorders itself).
// Each tab opens the menu place `terminal.tab` (right-click, the Menu key, Shift+F10), drawn by
// the shell with the context `{ session, first, last, ended, restartable, restored }` (and `named`
// when the session has a name of its own; `first` and `last` hide Move left and Move right at the
// ends, `ended` and `restartable` show Close all ended and Restart, `restored` hides Rename and
// Reset name); F2 or a double-click
// on a tab turns its label into a field (`editing`).

import { el, insert, remove, setProp, type ElementNode, type MutationRecord, type TabMark } from "@papote/plugin/view";
import { NAME_MAX } from "./model.ts";

/** The `shell.menu` place of a strip tab, offered in the manifest (`offer.tab`). */
export const TAB_MENU = "terminal.tab";

/** What one tab shows. */
export interface TabView {
  key: string;
  label: string;
  icon: string;
  /** The pill after the label (an agent's session: `bot`, its `label` naming the conversation). */
  mark?: TabMark;
  current: boolean;
  /** The session has a name of its own: the menu then offers Reset name. */
  named: boolean;
  /** The session ended (its program exited, or a server restart): the menu offers Close all ended. */
  ended: boolean;
  /** It can be started anew from its tab: the menu offers Restart. */
  restartable: boolean;
  /** A tab whose session ended with a server restart: no core session, so no Rename or Reset name. */
  restored: boolean;
}

/** What the strip asks of the tab, by session. */
export interface StripActions {
  select: (key: string) => void;
  close: (key: string) => void;
  /** F2 or a double-click: the person wants to rename `key`. */
  edit: (key: string) => void;
  /** The field of `key` was kept with `value` (trimmed, not empty, changed). */
  rename: (key: string, value: string) => void;
  /** The field of `key` was left (Escape, empty or unchanged). */
  cancel: (key: string) => void;
  /** A drag or Ctrl+Shift+← →: `key` goes to index `to` of the strip. */
  reorder: (key: string, to: number) => void;
}

interface Drawn {
  view: TabView;
  node: ElementNode<"ui-tab">;
  /** The menu context drawn, as JSON. */
  context: string;
}

const PROPS = ["label", "icon", "current"] as const;

/**
 * The menu's context: the session, whether it is the first or the last tab (Move left and Move
 * right are `when` it is not), whether it ended and can be restarted (Close all ended and Restart),
 * and `named` only when it has a name (Reset name is `when` it is there).
 */
function contextOf(view: TabView, i: number, count: number): Record<string, string | boolean> {
  const place = { session: view.key, first: i === 0, last: i === count - 1, ended: view.ended, restartable: view.restartable, restored: view.restored };
  return view.named ? { ...place, named: "1" } : place;
}

/** The indexes of the longest increasing run (not contiguous) of `values`: the tabs that need not move. */
export function steady(values: readonly number[]): Set<number> {
  // O(n²): a strip holds at most 64 tabs.
  const length = values.map(() => 1);
  const prev = values.map(() => -1);
  values.forEach((v, i) => {
    for (let j = 0; j < i; j++) {
      if ((values[j] as number) < v && (length[j] as number) + 1 > (length[i] as number)) {
        length[i] = (length[j] as number) + 1;
        prev[i] = j;
      }
    }
  });
  let at = length.reduce((best, l, i) => (l > (length[best] ?? 0) ? i : best), 0);
  const out = new Set<number>();
  while (at >= 0 && at < values.length) {
    out.add(at);
    at = prev[at] as number;
  }
  return out;
}

export class Strip {
  readonly node: ElementNode<"ui-tabs">;
  private readonly drawn: Drawn[] = [];
  /** The tab whose label is a field; its label is left alone until the rename ends. */
  private editing: string | null = null;

  constructor(label: string, actions: StripActions) {
    this.node = el("ui-tabs", { label, keys: ["F2"], reorderable: true }, [], {
      reorder: (e) => { actions.reorder(e.key, e.to); },
      select: (e) => { actions.select(e.key); },
      close: (e) => { actions.close(e.key); },
      activate: (e) => { actions.edit(e.key); },
      rename: (e) => { actions.rename(e.key, e.value); },
      renamecancel: (e) => { actions.cancel(e.key); },
      key: (e) => { if (e.name === "F2" && e.key !== undefined) actions.edit(e.key); },
    });
  }

  /** The tab of `key` drawn as a field holding `name`; nothing when it is not drawn. */
  edit(key: string, name: string): MutationRecord[] {
    const known = this.drawn.find((d) => d.view.key === key);
    if (!known) return [];
    this.editing = key;
    return [setProp(known.node, "label", name), setProp(known.node, "maxLength", NAME_MAX), setProp(known.node, "editing", true)];
  }

  /** The rename of `key` is over: the tab shows `label` (else its latest one) again. */
  end(key: string, label?: string): MutationRecord[] {
    const known = this.drawn.find((d) => d.view.key === key);
    if (this.editing === key) this.editing = null;
    if (!known) return [];
    if (label !== undefined) known.view = { ...known.view, label };
    return [setProp(known.node, "editing", false), setProp(known.node, "label", known.view.label)];
  }

  /** The records that make the strip show `tabs`, in their order. */
  records(tabs: readonly TabView[]): MutationRecord[] {
    const out: MutationRecord[] = [];
    const wanted = new Set(tabs.map((t) => t.key));
    // Gone sessions first, from the end so the indexes hold.
    for (let i = this.drawn.length - 1; i >= 0; i--) {
      if (!wanted.has((this.drawn[i] as Drawn).view.key)) {
        out.push(remove(this.node, i));
        this.drawn.splice(i, 1);
      }
    }
    // The rest keep their nodes where they are already in the order asked for; the others are
    // removed here and drawn anew at their place below.
    const at = new Map(tabs.map((t, i) => [t.key, i]));
    const keep = steady(this.drawn.map((d) => at.get(d.view.key) as number));
    for (let i = this.drawn.length - 1; i >= 0; i--) {
      if (keep.has(i)) continue;
      out.push(remove(this.node, i));
      if (this.editing === (this.drawn[i] as Drawn).view.key) this.editing = null;
      this.drawn.splice(i, 1);
    }
    tabs.forEach((view, i) => {
      const context = contextOf(view, i, tabs.length);
      const known = this.drawn[i];
      if (known?.view.key === view.key) {
        for (const name of PROPS) {
          if (known.view[name] === view[name] || (name === "label" && this.editing === view.key)) continue;
          out.push(setProp(known.node, name, view[name]));
        }
        if (JSON.stringify(known.view.mark) !== JSON.stringify(view.mark) && view.mark !== undefined) out.push(setProp(known.node, "mark", view.mark));
        if (known.context !== JSON.stringify(context)) out.push(setProp(known.node, "menuContext", context));
        known.view = view;
        known.context = JSON.stringify(context);
        return;
      }
      const node = el("ui-tab", {
        key: view.key, label: view.label, icon: view.icon, current: view.current, closable: true,
        menu: TAB_MENU, menuContext: context, ...(view.mark === undefined ? {} : { mark: view.mark }),
      });
      out.push(insert(this.node, i, node));
      this.drawn.splice(i, 0, { view, node, context: JSON.stringify(context) });
    });
    return out;
  }
}
