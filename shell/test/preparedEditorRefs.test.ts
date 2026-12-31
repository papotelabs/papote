// @vitest-environment jsdom
// The editor's `file` and `conversation` inputs (ui/settings/PreparedInputEditor.tsx): both in the
// type list with their hint, a file's default path checked with the core's rules, a conversation's
// default dropped when an input switches to it, so the draft checked and saved holds none.

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { formOf } from "../src/state/preparedForm";
import { inputFormOf } from "../src/state/preparedInputs";
import { PC_INPUT_PAIR } from "../src/ui/settings/preparedLook";
import { action, mountEditor, stubPage, text, type, unmount, validCheck } from "./preparedEditorMount";

beforeAll(stubPage);
afterEach(unmount);

const editor = () => document.querySelector<HTMLElement>("[data-input-editor]");
const inputField = (name: string) => editor()?.querySelector<HTMLInputElement>(`[data-input-field="${name}"]`) ?? null;
const pickType = (kind: string) => {
  const select = editor()?.querySelector<HTMLSelectElement>('select[data-input-field="type"]');
  if (!select) throw new Error("no type select");
  select.value = kind;
  select.dispatchEvent(new Event("change", { bubbles: true }));
};

describe("a file input in the editor", () => {
  it("is offered as File, says the message gets the path, and checks its default path", async () => {
    mountEditor();
    action("input-add")?.click();
    await vi.waitFor(() => { expect(editor()).not.toBeNull(); });
    const options = [...(editor()?.querySelector<HTMLSelectElement>('select[data-input-field="type"]')?.options ?? [])];
    expect(options.map((o) => o.textContent).slice(-2)).toEqual(["File", "Conversation"]);
    pickType("file");
    expect(editor()?.textContent).toContain("its path relative to the workspace folder, never its contents");
    expect(inputField("default")?.placeholder).toBe("docs/spec.md");
    type(inputField("default"), "../secrets.txt");
    expect(editor()?.querySelector('[data-input-error="default"]')?.textContent).toContain("\"..\"");
    expect(inputField("default")?.getAttribute("aria-invalid")).toBe("true");
    type(inputField("default"), "docs/spec.md");
    expect(editor()?.querySelector('[data-input-error="default"]')).toBeNull();
  });
});

describe("a conversation input in the editor", () => {
  it("has no default field, drops the default it had, and the draft checked holds none", async () => {
    const initial = { ...formOf(null), inputs: [inputFormOf({ name: "ref", type: "text", default: "c_01" })] };
    const { check } = mountEditor({ initial, check: () => Promise.resolve(validCheck()) });
    type(text("title"), "T");
    type(text("prompt"), "{{ input.ref }}");
    action("input-edit")?.click();
    await vi.waitFor(() => { expect(editor()).not.toBeNull(); });
    pickType("conversation");
    expect(editor()?.textContent).toContain("its title and id, never its messages");
    expect(inputField("default")).toBeNull();
    expect(inputField("required")).not.toBeNull();
    // Required alone takes the row.
    expect(editor()?.querySelector<HTMLElement>('[data-part="input-default"]')?.className).not.toBe(PC_INPUT_PAIR);
    await vi.waitFor(() => { expect(check.mock.calls.at(-1)?.[0].draft.inputs).toEqual([{ name: "ref", type: "conversation" }]); });
    pickType("text");
    expect(inputField("default")?.value).toBe("");
  });
});
