// @vitest-environment jsdom
// The editor's parts, drawn: Where it shows (chips, More places, at most eight, a plugin's fixed,
// the facts the places share), the Insert menus (at the cursor, around the selection, the focus
// back in the template; env asked by name and only for the person's own), and the input variables
// (Add input with the focus on its name, live errors under their field, Remove).

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { INPUT_KINDS, defaultSummary, inputFormOf, kindLabel } from "../src/state/preparedInputs";
import { formOf } from "../src/state/preparedForm";
import { placesOf } from "../src/state/preparedSettings";
import { PC_INPUT_PAIR, PC_INPUT_TEXT } from "../src/ui/settings/preparedLook";
import { presetFixture } from "./preparedFixtures";
import { action, mountEditor, saveOn, stubPage, text, type, unmount, validCheck } from "./preparedEditorMount";

beforeAll(stubPage);
afterEach(unmount);

const chip = (place: string) => document.querySelector<HTMLButtonElement>(`[data-place="${place}"]`);
const pressed = (place: string) => chip(place)?.getAttribute("aria-pressed");
const menu = (name: string) => document.querySelector<HTMLElement>(`[data-menu="${name}"]`);
const openInsert = async (kind: string) => {
  document.querySelector<HTMLButtonElement>(`[data-insert-menu="${kind}"]`)?.click();
  await vi.waitFor(() => { expect(menu(`insert-${kind}`)).not.toBeNull(); });
};
const pick = (label: string) => {
  [...document.querySelectorAll<HTMLButtonElement>("[data-insert]")].find((b) => b.dataset.insert === label)?.click();
};

describe("where it shows", () => {
  it("toggles Papote's places and says which facts they share", () => {
    mountEditor();
    expect(pressed("start")).toBe("true");
    expect(pressed("new-menu")).toBe("false");
    chip("conversation/message")?.click();
    expect(pressed("conversation/message")).toBe("true");
    const facts = () => document.querySelector('[data-part="facts"]')?.textContent ?? "";
    expect(facts()).toContain("The places chosen all give fact.workspace and fact.plugin.");
    expect(facts()).toContain("Only A message gives fact.message.");
    chip("start")?.click();
    chip("conversation/message")?.click();
    // None chosen: the fault shows under the chips.
    expect(document.querySelector('[data-field-error="places"]')?.textContent).toBe("Choose where it shows.");
    expect(document.querySelector('[data-action="places-more"]')).toBeNull();
  });

  it("keeps a plugin's places as its manifest names them, not editable", () => {
    mountEditor({ preset: presetFixture("files.explain", { places: ["files.editor-selection", "conversation/message"] }) });
    const chips = [...document.querySelectorAll<HTMLElement>('[data-field="places"] [data-place]')];
    expect(chips.map((c) => c.dataset.place)).toEqual(["files.editor-selection", "conversation/message"]);
    expect(chips.every((c) => c.tagName !== "BUTTON")).toBe(true);
    expect(document.body.textContent).toContain("keeps the places its plugin names");
  });

  it("adds a plugin's place from More places, with where it comes from", async () => {
    mountEditor({ places: [...placesOf(undefined, [], []), { place: "files.row", label: "Files: row", plugin: "Files", facts: ["path"] }] });
    document.querySelector<HTMLButtonElement>('[data-action="places-more"]')?.click();
    const item = () => document.querySelector<HTMLButtonElement>('[data-place-option="files.row"]');
    await vi.waitFor(() => { expect(item()).not.toBeNull(); });
    expect(item()?.textContent).toContain("from Files");
    item()?.click();
    expect(pressed("files.row")).toBe("true");
    expect(document.querySelector('[data-action="places-more"]')).toBeNull();
    expect(document.querySelector('[data-part="facts"]')?.textContent).toContain("Only Files: row gives fact.path.");
  });

  it("moves the focus to More places when a plugin's place is taken off, its chip going with it", async () => {
    const row = { place: "files.row", label: "Files: row", plugin: "Files", facts: ["path"] };
    mountEditor({ places: [...placesOf(undefined, [], []), row], initial: { ...formOf(null), places: ["start", "files.row"] } });
    expect(document.querySelector('[data-action="places-more"]')).toBeNull();
    chip("files.row")?.focus();
    chip("files.row")?.click();
    expect(chip("files.row")).toBeNull();
    await vi.waitFor(() => { expect(document.activeElement).toBe(document.querySelector('[data-action="places-more"]')); });
  });

  it("allows no more than eight places", () => {
    const own = presetFixture("own.1", { places: ["start", "a.one", "a.two", "a.three", "a.four", "a.five", "a.six"] });
    mountEditor({ preset: { ...own } });
    chip("new-menu")?.click();
    expect(pressed("new-menu")).toBe("true");
    expect(chip("conversation/message")?.disabled).toBe(true);
    chip("a.one")?.click();
    expect(chip("conversation/message")?.disabled).toBe(false);
  });
});

describe("the Insert menus", () => {
  it("puts a Papote variable at the cursor and gives the focus back to the template", async () => {
    mountEditor();
    const area = text("prompt");
    type(area, "Hi !");
    area?.setSelectionRange(3, 3);
    await openInsert("papote");
    pick("{{ papote.branch }}");
    expect(area?.value).toBe("Hi {{ papote.branch }}!");
    expect(document.activeElement).toBe(area);
    expect(area?.selectionStart).toBe(22);
    await vi.waitFor(() => { expect(menu("insert-papote")).toBeNull(); });
    expect(document.activeElement).toBe(area);
  });

  it("wraps the selection in a block, and lists the facts by how many places give them", async () => {
    mountEditor();
    chip("conversation/message")?.click();
    const area = text("prompt");
    type(area, "urgent");
    area?.setSelectionRange(0, 6);
    await openInsert("block");
    expect(menu("insert-block")?.textContent).toContain("{%- … -%} trims the whitespace around a tag");
    pick("{% if … %}…{% endif %}");
    expect(area?.value).toBe("{% if condition %}urgent{% endif %}");
    expect(area?.value.slice(area.selectionStart ?? 0, area.selectionEnd ?? 0)).toBe("condition");
    await openInsert("fact");
    expect(menu("insert-fact")?.textContent).toContain("Every place chosen");
    expect(menu("insert-fact")?.textContent).toContain("only at A message");
  });

  it("puts a filter inside the expression the cursor is in", async () => {
    mountEditor();
    const area = text("prompt");
    type(area, "{{ input.name }}");
    area?.setSelectionRange(5, 5);
    await openInsert("filter");
    pick("| upper");
    expect(area?.value).toBe("{{ input.name | upper }}");
  });

  it("asks an env variable's name, refusing a bad one, for the person's own only", async () => {
    mountEditor();
    const area = text("prompt");
    type(area, "");
    document.querySelector<HTMLButtonElement>('[data-insert-menu="env"]')?.click();
    const name = () => document.querySelector<HTMLInputElement>('[data-field="env-name"]');
    await vi.waitFor(() => { expect(name()).not.toBeNull(); });
    type(name(), "1BAD");
    action("insert-env")?.click();
    expect(document.querySelector('[data-popover="insert-env"]')?.textContent).toContain("Letters, digits and _");
    type(name(), "GITHUB_USER");
    action("insert-env")?.click();
    expect(area?.value).toBe("{{ env.GITHUB_USER }}");
    expect(document.activeElement).toBe(area);
    unmount();
    mountEditor({ preset: presetFixture("files.explain") });
    expect(document.querySelector<HTMLButtonElement>('[data-insert-menu="env"]')?.disabled).toBe(true);
  });

  it("inserts an input by its kind, and says when there is none", async () => {
    mountEditor({ initial: { ...formOf(null), inputs: [inputFormOf({ name: "urgent", type: "bool" })] } });
    const area = text("prompt");
    type(area, "");
    await openInsert("input");
    pick("input.urgent");
    expect(area?.value).toBe("{% if input.urgent %}…{% endif %}");
    unmount();
    mountEditor();
    await openInsert("input");
    expect(menu("insert-input")?.textContent).toContain("No input yet");
  });
});

describe("input variables", () => {
  const editor = () => document.querySelector<HTMLElement>("[data-input-editor]");
  const inputField = (name: string) => editor()?.querySelector<HTMLInputElement | HTMLTextAreaElement>(`[data-input-field="${name}"]`) ?? null;

  it("adds one with the focus on its name, checks it live and keeps the template check off while it is wrong", async () => {
    const { check } = mountEditor({ check: () => Promise.resolve(validCheck()) });
    type(text("title"), "T");
    type(text("prompt"), "{{ input.input1 }}");
    action("input-add")?.click();
    await vi.waitFor(() => { expect(document.activeElement).toBe(inputField("name")); });
    expect(inputField("name")?.value).toBe("input1");
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    type(inputField("name"), "1st");
    expect(editor()?.querySelector('[data-input-error="name"]')?.textContent).toContain("Letters, digits and _");
    expect(inputField("name")?.getAttribute("aria-invalid")).toBe("true");
    // The same editor stays, the focus with it, as the name is typed.
    expect(document.activeElement).toBe(inputField("name"));
    expect(saveOn()).toBe(false);
    const asked = check.mock.calls.length;
    type(inputField("name"), "ticket");
    await vi.waitFor(() => { expect(check.mock.calls.length).toBeGreaterThan(asked); });
    expect(check.mock.calls.at(-1)?.[0].draft.inputs).toEqual([{ name: "ticket", type: "text" }]);
  });

  it("keeps an editor a fault opened open once the fault is fixed, until Edit closes it", () => {
    mountEditor({ initial: { ...formOf(null), inputs: [inputFormOf({ name: "1st", type: "text" })] } });
    expect(editor()).not.toBeNull();
    expect(action("input-edit")?.getAttribute("aria-expanded")).toBe("true");
    type(inputField("name"), "ticket");
    expect(editor()?.querySelector('[data-input-error="name"]')).toBeNull();
    expect(editor()).not.toBeNull();
    action("input-edit")?.click();
    expect(editor()).toBeNull();
    expect(action("input-edit")?.getAttribute("aria-expanded")).toBe("false");
  });

  /** Picks the type in its select, as a keyboard or a click on an option does. */
  const pickType = (kind: string) => {
    const select = editor()?.querySelector<HTMLSelectElement>('select[data-input-field="type"]');
    if (!select) throw new Error("no type select");
    select.value = kind;
    select.dispatchEvent(new Event("change", { bubbles: true }));
  };

  it("asks a choice's choices, offers them as its default, and removes an input", async () => {
    mountEditor();
    action("input-add")?.click();
    await vi.waitFor(() => { expect(editor()).not.toBeNull(); });
    pickType("choice");
    expect(editor()?.querySelector('[data-input-error="choices"]')?.textContent).toBe("Give 1 to 50 choices, one per line.");
    type(inputField("choices"), "quick\nfull");
    const def = editor()?.querySelector<HTMLSelectElement>('select[data-input-field="default"]');
    expect([...(def?.options ?? [])].map((o) => o.value)).toEqual(["", "quick", "full"]);
    pickType("bool");
    expect(editor()?.querySelector('[data-input-field="required"]')).toBeNull();
    action("input-remove")?.click();
    expect(document.querySelector("[data-input]")).toBeNull();
    await vi.waitFor(() => { expect(document.activeElement).toBe(action("input-add")); });
  });

  it("fits a narrow column: the type is a labelled select, a yes/no's default takes the whole width", async () => {
    mountEditor();
    action("input-add")?.click();
    await vi.waitFor(() => { expect(editor()).not.toBeNull(); });
    const select = editor()?.querySelector<HTMLSelectElement>('select[data-input-field="type"]');
    expect([...(select?.options ?? [])].map((o) => o.value)).toEqual([...INPUT_KINDS]);
    expect([...(select?.options ?? [])].map((o) => o.textContent)).toEqual(INPUT_KINDS.map(kindLabel));
    expect(select?.closest("label")?.textContent ?? select?.labels[0]?.textContent).toContain("Type");
    const defaultPart = () => editor()?.querySelector<HTMLElement>('[data-part="input-default"]');
    expect(defaultPart()?.className).toBe(PC_INPUT_PAIR);
    pickType("bool");
    expect(defaultPart()?.className).not.toBe(PC_INPUT_PAIR);
    expect(defaultPart()?.children).toHaveLength(1);
  });

  it("stacks an input's name, label and type in one cell, each with its whole text in a title", () => {
    const urgent = inputFormOf({ name: "urgent", label: "Urgent", type: "bool" });
    mountEditor({ initial: { ...formOf(null), inputs: [urgent] } });
    const cell = document.querySelector<HTMLElement>('[data-input] [data-part="input-text"]');
    expect(cell?.className).toBe(PC_INPUT_TEXT);
    const summary = `${kindLabel("bool")} · ${defaultSummary(urgent)}`;
    expect([...(cell?.children ?? [])].map((c) => c.getAttribute("title"))).toEqual(["input.urgent", "Urgent", summary]);
    expect([...(cell?.children ?? [])].map((c) => c.textContent)).toEqual(["input.urgent", "Urgent", summary]);
    // Edit and Remove stay on the row, beside the cell.
    expect(cell?.parentElement?.querySelector('[data-action="input-edit"]')).not.toBeNull();
    expect(cell?.parentElement?.querySelector('[data-action="input-remove"]')).not.toBeNull();
  });
});
