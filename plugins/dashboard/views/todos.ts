// The Todos panel (wiki: Dashboard plugin › Todos): a box to add, a checkbox and a delete button
// per item, "3 of 5 done" and Clear done. The list is the panel's own (`config.items`); each change
// is one of the backend's todo operations, applied to the file as it is now. The box and its text
// stay when the list changes; only the list is drawn again.

import { el, insert, remove, send, setProp, setText, text, type ElementNode, type MutationRecord, type WireText } from "@papote/plugin/view";
import { todoItems, type PanelData, type TodoItem } from "../shared/types.ts";
import type { PanelHost } from "./frame.ts";

export class TodosBody {
  readonly node: ElementNode<"ui-stack">;
  private readonly field: ElementNode<"ui-text-field">;
  private readonly error: WireText;
  private list: ElementNode<"ui-stack">;
  private typed = "";
  private shownItems = "";
  private gone = false;

  private readonly host: PanelHost;
  private panel: PanelData;

  constructor(host: PanelHost, panel: PanelData) {
    this.host = host;
    this.panel = panel;
    const w = host.w;
    this.field = el("ui-text-field", { label: w.t("newTodo", { title: panel.title }), placeholder: w.t("addTodo") }, [], {
      input: (p) => { this.typed = p.value; },
      submit: () => void this.add(),
    });
    this.error = text("");
    this.list = this.buildList();
    this.node = el("ui-stack", { gap: 2 }, [
      el("ui-row", { gap: 2, align: "end", wrap: true }, [this.field, el("ui-button", {}, [w.t("add")], { press: () => void this.add() })]),
      el("ui-text", { tone: "danger" }, [this.error]),
      this.list,
    ]);
  }

  dispose(): void {
    this.gone = true;
  }

  update(panel: PanelData): MutationRecord[] {
    const out: MutationRecord[] = [];
    if (panel.title !== this.panel.title) out.push(setProp(this.field, "label", this.host.w.t("newTodo", { title: panel.title })));
    this.panel = panel;
    if (JSON.stringify(todoItems(panel.config)) === this.shownItems) return out;
    out.push(remove(this.node, 2));
    this.list = this.buildList();
    out.push(insert(this.node, 2, this.list));
    return out;
  }

  private buildList(): ElementNode<"ui-stack"> {
    const w = this.host.w;
    const items = todoItems(this.panel.config);
    this.shownItems = JSON.stringify(items);
    if (items === null) return el("ui-stack", {}, [el("ui-text", { tone: "warning" }, [w.t("todosUnreadable")])]);
    const rows = items.map((item) => this.row(item));
    const done = items.filter((i) => i.done).length;
    const foot = el("ui-row", { gap: 2, justify: "between", align: "center" }, [
      el("ui-text", { size: "small", emphasis: "low" }, [items.length === 0 ? w.t("nothingToDo") : w.t("doneCount", { done, total: items.length })]),
      ...(done > 0 ? [el("ui-button", { emphasis: "low", size: "small" }, [w.t("clearDone")], { press: () => void this.run("clear-done", {}) })] : []),
    ]);
    return el("ui-stack", { gap: 1 }, [...rows, foot]);
  }

  private row(item: TodoItem): ElementNode<"ui-row"> {
    const w = this.host.w;
    const box = el("ui-checkbox", { label: item.text, checked: item.done }, [], { change: (p) => void this.tick(box, item, p.checked) });
    return el("ui-row", { gap: 2, justify: "between", align: "center" }, [
      box,
      el("ui-icon-button", { icon: "trash-2", label: w.t("deleteTodo", { text: item.text }), size: "small" }, [], { press: () => void this.run("remove", { todo: item.id }) }),
    ]);
  }

  private async add(): Promise<void> {
    const value = this.typed.trim();
    if (value === "") return;
    if ((await this.run("add", { text: value })) && !this.gone) {
      this.typed = "";
      send(setProp(this.field, "value", ""));
    }
  }

  /**
   * Ticks or unticks an item. The shell has already toggled the box: when the tick is not saved
   * (and the list was not drawn again meanwhile) the box goes back to the item's saved state.
   */
  private async tick(box: ElementNode<"ui-checkbox">, item: TodoItem, done: boolean): Promise<void> {
    const list = this.list;
    if (!(await this.run("set", { todo: item.id, done })) && !this.gone && this.list === list) send(setProp(box, "checked", item.done));
  }

  /** Runs one operation; shows why it failed, keeping the list as it was. */
  private async run(op: "add" | "set" | "remove" | "clear-done", args: Record<string, unknown>): Promise<boolean> {
    const why = await this.host.todo(op, { instance: this.panel.id, ...args });
    if (this.gone) return why === null;
    send(setText(this.error, why === null ? "" : this.host.w.t("todosFailed", { reason: why })));
    return why === null;
  }
}
