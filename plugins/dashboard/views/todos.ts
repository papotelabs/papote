// The Todos panel (wiki: Dashboard plugin › Todos): a box to add, a checkbox (a done item's label
// struck through) and a delete button per item, "3 of 5 done" and Clear done. The list is the panel's own (`config.items`); each change
// is one of the backend's todo operations, applied to the file as it is now. The box and its text
// stay when the list changes; only the list is drawn again. Its text is kept until added
// (views/drafts.ts), so it comes back after a tab switch or a restart. An operation that failed is told by
// the page in a toast (views/failures.ts): the list stays as it was.

import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { todoItems, type PanelData, type TodoItem } from "../shared/types.ts";
import { drafts, keepText } from "./drafts.ts";
import type { PanelHost } from "./frame.ts";

export class TodosBody {
  readonly node: ElementNode<"ui-stack">;
  private readonly field: ElementNode<"ui-text-field">;
  private list: ElementNode;
  private typed = "";
  private shownItems = "";
  private gone = false;

  private readonly host: PanelHost;
  private panel: PanelData;

  constructor(host: PanelHost, panel: PanelData) {
    this.host = host;
    this.panel = panel;
    const w = host.w;
    // The field takes the room the button leaves, on one line whatever the panel's width. Its label
    // is its name only: drawn above it, the field keeps its own width and a quarter-width panel scrolls sideways.
    // What was typed and not added yet is kept (views/drafts.ts).
    this.typed = drafts().todos.get(panel.id) ?? "";
    this.field = el("ui-text-field", { label: w.t("newTodo", { title: panel.title }), labelHidden: true, placeholder: w.t("addTodo"), grow: true, ...(this.typed === "" ? {} : { value: this.typed }) }, [], {
      input: (p) => {
        this.typed = p.value;
        keepText(drafts().todos, this.panel.id, p.value);
      },
      submit: () => void this.add(),
    });
    this.list = this.buildList();
    this.node = el("ui-stack", { gap: 2 }, [this.list, el("ui-row", { gap: 2, align: "center" }, [this.field, el("ui-button", {}, [w.t("add")], { press: () => void this.add() })])]);
  }

  dispose(): void {
    this.gone = true;
  }

  update(panel: PanelData): MutationRecord[] {
    const out: MutationRecord[] = [];
    if (panel.title !== this.panel.title) out.push(setProp(this.field, "label", this.host.w.t("newTodo", { title: panel.title })));
    this.panel = panel;
    if (JSON.stringify(todoItems(panel.config)) === this.shownItems) return out;
    out.push(remove(this.node, 0));
    this.list = this.buildList();
    out.push(insert(this.node, 0, this.list));
    return out;
  }

  private buildList(): ElementNode {
    const w = this.host.w;
    const items = todoItems(this.panel.config);
    this.shownItems = JSON.stringify(items);
    if (items === null) return el("ui-stack", {}, [el("ui-text", { tone: "warning" }, [w.t("todosUnreadable")])]);
    // An empty list says so; the box under it is its action.
    if (items.length === 0) return el("ui-empty", { title: w.t("nothingToDo"), icon: "square-check" });
    const rows = items.map((item) => this.row(item));
    const done = items.filter((i) => i.done).length;
    const foot = el("ui-row", { gap: 2, justify: "between", align: "center" }, [
      el("ui-text", { size: "small", emphasis: "low" }, [w.t("doneCount", { done, total: items.length })]),
      ...(done > 0 ? [el("ui-button", { emphasis: "low", size: "small" }, [w.t("clearDone")], { press: () => void this.run("clear-done", {}) })] : []),
    ]);
    return el("ui-stack", { gap: 1 }, [...rows, foot]);
  }

  private row(item: TodoItem): ElementNode<"ui-row"> {
    const w = this.host.w;
    // A done item's label is struck through and muted (`done`).
    const box = el("ui-checkbox", { label: item.text, checked: item.done, ...(item.done ? { done: true } : {}) }, [], { change: (p) => void this.tick(box, item, p.checked) });
    return el("ui-row", { gap: 2, justify: "between", align: "center" }, [
      box,
      el("ui-icon-button", { icon: "trash-2", label: w.t("deleteTodo", { text: item.text }), size: "small" }, [], { press: () => void this.run("remove", { todo: item.id }) }),
    ]);
  }

  private async add(): Promise<void> {
    const value = this.typed.trim();
    if (value === "") return;
    if (!(await this.run("add", { text: value }))) return;
    drafts().todos.delete(this.panel.id);
    if (!this.gone) {
      this.typed = "";
      send(setProp(this.field, "value", ""));
    }
  }

  /**
   * Ticks or unticks an item. The shell has already toggled the box; its look follows at once.
   * When the tick is not saved (and the list was not drawn again meanwhile) the box and its look
   * go back to the item's saved state.
   */
  private async tick(box: ElementNode<"ui-checkbox">, item: TodoItem, done: boolean): Promise<void> {
    const list = this.list;
    send(setProp(box, "done", done));
    if (!(await this.run("set", { todo: item.id, done })) && !this.gone && this.list === list) send(setProp(box, "checked", item.done), setProp(box, "done", item.done));
  }

  /** Runs one operation; answers whether it was done (why not is the page's toast). */
  private run(op: "add" | "set" | "remove" | "clear-done", args: Record<string, unknown>): Promise<boolean> {
    return this.host.todo(op, { instance: this.panel.id, ...args });
  }
}
