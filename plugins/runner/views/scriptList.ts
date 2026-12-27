// The left side of the Runner tab: the scripts as a virtual `ui-list`, each row with its state
// and ▶ / ■, under its `ui-page-header` (**Scripts**, where they are kept, **New script**). Several rows can be selected (Ctrl- and
// Shift-click, Shift-arrows, Ctrl+A); a right-click, the Menu key or Shift+F10 asks the tab for
// its menu (menu.ts), and Delete for the deletion of what is selected. The tab owns the selection:
// this draws it, and sends the list only what changed.

import { el, insert, remove, send, setProp, virtualRows, type ElementNode, type SelectPayload, type VirtualRows } from "@papote/plugin/view";
import { keyOf, type Listing } from "./model.ts";
import { Place } from "@papote/plugin-common/place";
import { scriptRow, type RowActions } from "./rows.ts";
import { sameKeys } from "./selection.ts";
import type { Strings } from "./strings.ts";

/** The keys the list hands to the tab: select all, and delete the selection. */
const SELECT_ALL = "Mod+A";
const DELETE = "Delete";

export interface ListHooks {
  listing(): Listing | null;
  /** Whether an action is under way for the script whose folded name is `key`. */
  busy(key: string): boolean;
  rows: RowActions;
  newScript(): void;
  select(p: SelectPayload): void;
  /** Enter or a double-click on a row. */
  activate(key: string): void;
  /** A right-click (`mouse`) or the Menu key (`key`), on the row `key` or off the rows. */
  menu(key: string | undefined, at: { x: number; y: number }, via: "mouse" | "key"): void;
  selectAll(): void;
  /** Delete, on the focused row `key`. */
  remove(key: string | undefined): void;
}

export class ScriptList {
  /** The whole left side. */
  readonly node: ElementNode;
  /** Above the list: what the right side would say, when the list is shown alone. */
  readonly note: Place;
  private readonly list: ElementNode<"ui-list">;
  private readonly rows: VirtualRows;
  private readonly hooks: ListHooks;
  /** What the rows show: they are drawn again only when it changes. */
  private sig = "";
  /** The selection the shell shows, as far as this view knows: its last `select`, or what this set. */
  private shown: string[] = [];

  constructor(hooks: ListHooks, w: Strings) {
    this.hooks = hooks;
    const count = () => hooks.listing()?.scripts.length ?? 0;
    this.rows = virtualRows({ insert, remove }, count, (i) => {
      const e = hooks.listing()?.scripts[i];
      return e ? scriptRow(e, i, w, Date.now(), e.name !== null && hooks.busy(keyOf(e.name)), hooks.rows) : null;
    }, { margin: 10 });
    this.list = el("ui-list", { count: count(), label: w.t("scriptList"), density: "regular", typeahead: true, multiselect: true, keys: [SELECT_ALL, DELETE] }, [], {
      range: ({ from, to }) => send(...this.rows.range(from, to)),
      select: (p) => {
        this.shown = p.selected;
        hooks.select(p);
      },
      activate: ({ key }) => hooks.activate(key),
      contextmenu: ({ key, x, y, via }) => hooks.menu(key, { x, y }, via),
      key: ({ name, key }) => {
        if (name === SELECT_ALL) hooks.selectAll();
        else if (name === DELETE) hooks.remove(key);
      },
    });
    this.rows.attach(this.list);
    const note = el("ui-stack", { gap: 0 }, []);
    this.note = new Place(note);
    const items = [{ key: "new", label: w.t("newScript"), icon: "plus" }];
    const head = el("ui-page-header", { title: w.t("scripts"), meta: w.t("keptIn", { path: hooks.listing()?.path ?? "" }) }, [
      el("ui-page-toolbar", { label: w.t("actions.list"), overflowLabel: w.t("moreActions"), items }, [], { press: () => hooks.newScript() }),
    ]);
    this.node = el("ui-stack", { gap: 0 }, [head, el("ui-stack", { gap: 2, pad: 3 }, [note, this.list])]);
  }

  /** Sends what changed: the rows, when what they show did, and the selection, when it is not `selected`. */
  update(busy: Iterable<string>, selected: readonly string[]): void {
    const l = this.hooks.listing();
    if (!l) return;
    // A running time is a `ui-time`, kept by the shell; only today's date is here, for the times of day that name another day.
    const sig = JSON.stringify([new Date().toDateString(), [...busy], l.scripts]);
    const records = [];
    if (sig !== this.sig) {
      this.sig = sig;
      records.push(setProp(this.list, "count", l.scripts.length), ...this.rows.refresh());
    }
    if (!sameKeys(selected, this.shown)) {
      this.shown = [...selected];
      records.push(setProp(this.list, "selected", this.shown));
    }
    if (records.length > 0) send(...records);
  }
}
