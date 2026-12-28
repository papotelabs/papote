// A form's Save feedback and its required fields (@papote/plugin-common/saveform), which the
// Runner's and QA's forms are made of and this plugin's coverage counts, against a stand-in shell:
// the footer's shape, the message shown, replaced, removed and taken over by the form that replaces
// this one, the Save button while the backend answers, and the required fields saying at the field
// that they are empty, in one batch of what changed.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ElementNode } from "@papote/plugin/view";
import type { RequiredFields } from "@papote/plugin-common/saveform";
import { FakeShell, type Node, type ShellRecord } from "@papote/plugin-common/testing";

class Shell extends FakeShell {
  init(): void {
    this.initView("shell.tab", { tab: "form", path: [], query: {} });
  }
}

let shell: Shell;
let view: typeof import("@papote/plugin/view");
let saveform: typeof import("@papote/plugin-common/saveform");

beforeEach(async () => {
  shell = new Shell();
  shell.install();
  vi.resetModules();
  view = await import("@papote/plugin/view");
  saveform = await import("@papote/plugin-common/saveform");
  view.onInit(() => undefined);
  shell.init();
  await shell.settle();
});

afterEach(() => {
  shell.post({ t: "dispose" });
});

async function settle(): Promise<void> {
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Draws `nodes` as the page's column, as a form would. */
async function draw(...nodes: ElementNode[]): Promise<void> {
  view.send(view.insert(view.ROOT_ID, 0, view.el("ui-stack", { gap: 0 }, nodes)));
  await settle();
}

const kids = (n: Node): Node[] => n.children.map((id) => shell.nodes.get(id) as Node);
const page = (): Node[] => kids(shell.one("ui-stack", { gap: 0 }));
const shape = (nodes: Node[]): unknown[] => nodes.map((n) => [n.tag, n.props]);
/** How many batches of records the view sent. */
const batches = (): number => shell.sent("mutations").length;

const LABELS = { save: "Save", saving: "Saving…" };

describe("SaveFeedback", () => {
  /** The message's place: the footer's second part. */
  const host = (): Node => page()[1] as Node;

  it("makes the footer: a divider, the message's row, then Cancel and Save at the end", async () => {
    const press = vi.fn();
    const cancel = vi.fn();
    const feedback = new saveform.SaveFeedback(LABELS, press);
    await draw(...feedback.footer("Cancel", cancel));
    expect(shape(page())).toEqual([
      ["ui-divider", {}],
      ["ui-row", {}],
      ["ui-row", { gap: 2, justify: "end", padInline: 3, padBlock: 2 }],
    ]);
    expect(host().children).toEqual([]);
    expect(feedback.shown).toBeNull();
    const buttons = kids(page()[2] as Node);
    expect(buttons.map((b) => [shell.textOf(b), b.props])).toEqual([
      ["Cancel", { emphasis: "low" }],
      ["Save", { tone: "primary", icon: "save" }],
    ]);
    shell.event(buttons[0] as Node, "press");
    await settle();
    expect([cancel.mock.calls.length, press.mock.calls.length]).toEqual([1, 0]);
    shell.event(buttons[1] as Node, "press");
    await settle();
    expect([cancel.mock.calls.length, press.mock.calls.length]).toEqual([1, 1]);
  });

  it("shows why Save was refused in the message's row, one message at a time, and removes it", async () => {
    const feedback = new saveform.SaveFeedback(LABELS, () => undefined);
    await draw(...feedback.footer("Cancel", () => undefined));
    const drawn = batches();

    feedback.showError("The name is taken");
    await settle();
    expect(feedback.shown).toBe("The name is taken");
    expect(shape(kids(host()))).toEqual([["ui-stack", { padInline: 3, padBlock: 2 }]]);
    const panel = kids(kids(host())[0] as Node);
    expect(shape(panel)).toEqual([["ui-panel", { tone: "danger" }]]);
    expect(shape(kids(panel[0] as Node))).toEqual([["ui-text", { size: "small" }]]);
    expect(shell.textOf(host())).toBe("The name is taken");

    feedback.showError("The command is empty");
    await settle();
    expect(feedback.shown).toBe("The command is empty");
    expect(kids(host())).toHaveLength(1);
    expect(shell.textOf(host())).toBe("The command is empty");
    // The old message out and the new one in: one batch.
    expect(batches()).toBe(drawn + 2);

    feedback.showError(null);
    await settle();
    expect(feedback.shown).toBeNull();
    expect(host().children).toEqual([]);
    expect(shell.all("ui-panel")).toEqual([]);

    // Nothing shown, nothing to say: nothing is sent.
    feedback.showError(null);
    await settle();
    expect(batches()).toBe(drawn + 3);
  });

  it("starts with the message of the form it replaces, drawn from the start", async () => {
    const first = new saveform.SaveFeedback(LABELS, () => undefined);
    await draw(...first.footer("Cancel", () => undefined));
    first.showError("The name is taken");
    await settle();
    const second = new saveform.SaveFeedback(LABELS, () => undefined, first.shown);
    expect(second.shown).toBe("The name is taken");
    view.send(view.remove(view.ROOT_ID, 0));
    await draw(...second.footer("Cancel", () => undefined));
    expect(shape(kids(host()))).toEqual([["ui-stack", { padInline: 3, padBlock: 2 }]]);
    expect(shell.all("ui-panel", { tone: "danger" })).toHaveLength(1);
    expect(shell.textOf(host())).toBe("The name is taken");

    second.showError(null);
    await settle();
    expect(second.shown).toBeNull();
    expect(host().children).toEqual([]);
  });

  it("disables Save and says it is saving while the backend answers", async () => {
    const feedback = new saveform.SaveFeedback(LABELS, () => undefined);
    await draw(...feedback.footer("Cancel", () => undefined));
    const save = (): Node => shell.one("ui-button", { tone: "primary" });

    feedback.setSaving(true);
    await settle();
    expect([save().props.disabled, shell.textOf(save())]).toEqual([true, "Saving…"]);

    feedback.setSaving(false);
    await settle();
    expect([save().props.disabled, shell.textOf(save())]).toEqual([false, "Save"]);
  });
});

describe("RequiredFields", () => {
  const MESSAGES = { name: "Enter a name", line: "Enter a command" };
  type Key = keyof typeof MESSAGES;

  /** The field of `key`, drawn as a form draws it. */
  function fieldOf(fields: RequiredFields<Key>, key: Key): ElementNode<"ui-text-field"> {
    return fields.bind(key, view.el("ui-text-field", { label: key, value: "", ...fields.props(key) }));
  }

  const errorOf = (key: Key): unknown => shell.one("ui-text-field", { label: key }).props.error ?? null;
  const errors = (): unknown[] => [errorOf("name"), errorOf("line")];
  /** Every prop the view set after the page was drawn: the field's label, the prop, its value. */
  const set = (): unknown[] =>
    shell.records
      .filter((r): r is Extract<ShellRecord, { op: "prop" }> => r.op === "prop")
      .map((r) => [shell.nodes.get(r.id)?.props.label, r.name, r.value]);

  it("says at each empty field that it is empty, sends only what changed, and answers whether none is", async () => {
    const fields = new saveform.RequiredFields(MESSAGES);
    await draw(fieldOf(fields, "name"), fieldOf(fields, "line"));
    expect(errors()).toEqual([null, null]);
    const drawn = batches();

    // Blank is empty; both errors go in one batch.
    expect(fields.check({ name: "  ", line: "" })).toBe(false);
    await settle();
    expect(errors()).toEqual(["Enter a name", "Enter a command"]);
    expect(batches()).toBe(drawn + 1);
    expect(set()).toEqual([["name", "error", "Enter a name"], ["line", "error", "Enter a command"]]);

    // The same again: nothing is sent.
    expect(fields.check({ name: "", line: "" })).toBe(false);
    await settle();
    expect(batches()).toBe(drawn + 1);

    // One filled: its error alone is cleared.
    expect(fields.check({ name: "dev", line: " " })).toBe(false);
    await settle();
    expect(errors()).toEqual([null, "Enter a command"]);
    expect(set().slice(2)).toEqual([["name", "error", null]]);

    expect(fields.check({ name: "dev", line: "pnpm dev" })).toBe(true);
    await settle();
    expect(errors()).toEqual([null, null]);
    expect(set().slice(3)).toEqual([["line", "error", null]]);

    // Emptied again after being filled: it says so again.
    expect(fields.check({ name: "", line: "pnpm dev" })).toBe(false);
    await settle();
    expect(errors()).toEqual(["Enter a name", null]);
  });

  it("clears a field's error once something is typed in it, and only then", async () => {
    const fields = new saveform.RequiredFields(MESSAGES);
    await draw(fieldOf(fields, "name"), fieldOf(fields, "line"));
    fields.check({ name: "", line: "" });
    await settle();
    const flagged = batches();

    fields.typed("name", "   ");
    await settle();
    expect(errors()).toEqual(["Enter a name", "Enter a command"]);
    expect(batches()).toBe(flagged);

    fields.typed("name", "d");
    await settle();
    expect(errors()).toEqual([null, "Enter a command"]);
    expect(batches()).toBe(flagged + 1);

    // It says nothing any more: typing on sends nothing.
    fields.typed("name", "de");
    await settle();
    expect(batches()).toBe(flagged + 1);
    expect(fields.check({ name: "de", line: "" })).toBe(false);
  });

  it("gives the fields that say they are empty to the form that replaces this one", async () => {
    const first = new saveform.RequiredFields(MESSAGES);
    expect(first.check({ name: "", line: "pnpm dev" })).toBe(false);
    const second = new saveform.RequiredFields(MESSAGES, first);
    expect(second.props("name")).toEqual({ error: "Enter a name" });
    expect(second.props("line")).toEqual({});
    await draw(fieldOf(second, "name"), fieldOf(second, "line"));
    expect(errors()).toEqual(["Enter a name", null]);

    second.typed("name", "dev");
    await settle();
    expect(errors()).toEqual([null, null]);
    // The form replaced keeps what it said.
    expect(first.props("name")).toEqual({ error: "Enter a name" });
  });

  it("keeps what a field not drawn yet says, and sends nothing for it", async () => {
    const fields = new saveform.RequiredFields(MESSAGES);
    await draw(fieldOf(fields, "name"));
    const drawn = batches();

    expect(fields.check({ name: "dev", line: "" })).toBe(false);
    await settle();
    expect(fields.props("line")).toEqual({ error: "Enter a command" });

    fields.typed("line", "pnpm dev");
    await settle();
    expect(fields.props("line")).toEqual({});
    expect(batches()).toBe(drawn);
    expect(fields.check({ name: "dev", line: "pnpm dev" })).toBe(true);
  });
});
