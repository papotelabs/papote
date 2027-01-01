// @vitest-environment jsdom
// The MCP add form and Edit, drawn: what the form checks itself shows at its field (described by
// it, marked invalid), the first bad field takes the focus, nothing is sent, and a field keeps
// its element (so its text and the focus) while its note changes.

import type { McpLinkView } from "@bindings/McpLinkView";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  testDraft: vi.fn(() => Promise.resolve({ outcome: "failed", reason: "did not answer" })),
  addLink: vi.fn((draft: { id: string }) => Promise.resolve({ id: draft.id })),
  enableLink: vi.fn(),
  updateLink: vi.fn(() => Promise.resolve({})),
}));
vi.mock("../src/state/mcpLinks", async (importOriginal) => ({ ...(await importOriginal<object>()), ...calls }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { McpAdd } from "../src/ui/settings/mcp/McpAdd";
import { McpEdit } from "../src/ui/settings/mcp/McpEdit";
import { resetKept } from "./keptReset";

const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.clearAllMocks(); resetKept(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const field = (host: HTMLElement, name: string) => {
  const el = host.querySelector<HTMLInputElement>(`[data-field="mcp-${name}"]`);
  if (el === null) throw new Error(`no field ${name}`);
  return el;
};
function type(el: HTMLInputElement, text: string): void {
  el.focus();
  el.value = text;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const leave = (el: HTMLInputElement) => { el.dispatchEvent(new FocusEvent("blur")); el.dispatchEvent(new FocusEvent("focusout", { bubbles: true })); };
/** The text of the note a field is described by, and whether it is an error. */
function note(el: HTMLInputElement): { text: string; error: boolean } {
  const p = document.getElementById(el.getAttribute("aria-describedby") ?? "");
  return { text: p?.textContent ?? "", error: p?.getAttribute("role") === "alert" };
}
const press = (host: HTMLElement, action: string) => { host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)?.click(); };
const fillIn = (host: HTMLElement, typed: Record<string, string>) => { for (const [name, text] of Object.entries(typed)) type(field(host, name), text); };
const pickOauth = (host: HTMLElement) => { host.querySelector<HTMLInputElement>('input[type="radio"][value="oauth"]')?.click(); };

const link = {
  id: "linear", name: "Linear", url: "https://mcp.linear.app/mcp", auth: "none", headerName: null, clientId: null, localAddress: null,
  callTimeoutSeconds: 60, secrets: { token: false, header: false, oauth: false }, tools: [], faults: [], on: [], status: { state: "connected" }, checkedAt: null, protocol: null,
} as unknown as McpLinkView;
const add = (taken: readonly string[] = []) => mount(() => createComponent(McpAdd, { snapshot, taken }));
const edit = (onDone = () => undefined) => mount(() => createComponent(McpEdit, { link, workspaceName: "Dev", onDone }));
const addOauth = () => { const host = add(["linear"]); pickOauth(host); return host; };

/** The form, what is typed, the button pressed, and the sentence under each bad field, the first of which takes the focus. */
const REFUSED: [string, () => HTMLElement, Record<string, string>, string, Record<string, string>][] = [
  ["Test with nothing typed", add, {}, "mcp-draft-test", { name: "Enter a name.", id: "Enter an ID.", url: "Enter the server's address." }],
  ["Test with a badly formed ID", add, { name: "Docs", id: "Bad ID", url: "https://docs.example/mcp" }, "mcp-draft-test", { id: "lower-case letters" }],
  ["Add of an OAuth server", addOauth, { name: "Linear", url: "http://example.com/mcp" }, "mcp-add-save", { id: "Another server already has the ID linear. Choose another.", url: "only for a server on this computer" }],
  ["Save of an edit, its fixed ID never checked", edit, { name: " ", url: "https://mcp.linear.app/mcp?key=1" }, "mcp-edit-save", { name: "Enter a name.", url: "Remove the ? or #" }],
];

describe("what the forms check themselves", () => {
  it.each(REFUSED)("%s: says each problem at its field, focuses the first, keeps what was typed and sends nothing", (_what, draw, typed, action, problems) => {
    const host = draw();
    fillIn(host, typed);
    press(host, action);
    for (const call of Object.values(calls)) expect(call).not.toHaveBeenCalled();
    for (const name of ["name", "id", "url"]) {
      const el = field(host, name);
      expect(note(el).error, name).toBe(name in problems);
      expect(el.getAttribute("aria-invalid"), name).toBe(name in problems ? "true" : null);
      expect(note(el).text).toContain(problems[name] ?? "");
      if (name in typed) expect(el.value).toBe(typed[name]);
    }
    const first = field(host, Object.keys(problems)[0] ?? "");
    expect(document.activeElement).toBe(first);
    // Typing in it again takes its error away, and it is still the same element.
    type(first, "docs");
    expect(field(host, Object.keys(problems)[0] ?? "")).toBe(first);
    expect(first.hasAttribute("aria-invalid")).toBe(false);
    expect(note(first).error).toBe(false);
  });
});

describe("the add form", () => {
  it("says what is wrong with an edited field when the focus leaves it", () => {
    const host = add(["docs"]);
    const url = field(host, "url");
    leave(url);
    expect(note(url).error).toBe(false);
    type(url, "https://user:pw@example.com/mcp");
    leave(url);
    expect(note(url)).toMatchObject({ error: true });
    expect(note(url).text).toContain("Remove the user name and password");
    type(url, "https://example.com/mcp");
    leave(url);
    expect(note(url).error).toBe(false);
    type(field(host, "name"), "Docs");
    leave(field(host, "id"));
    expect(note(field(host, "id")).error).toBe(false);
    type(field(host, "id"), "docs");
    leave(field(host, "id"));
    expect(note(field(host, "id")).text).toBe("Another server already has the ID docs. Choose another.");
  });

  it("sends a Test once the fields pass, a local http address included", async () => {
    const host = add();
    fillIn(host, { name: "Local nine", url: "http://127.0.0.1:9/mcp" });
    press(host, "mcp-draft-test");
    await vi.waitFor(() => { expect(calls.testDraft).toHaveBeenCalledTimes(1); });
    expect(calls.testDraft).toHaveBeenCalledWith({ id: "local-nine", name: "Local nine", url: "http://127.0.0.1:9/mcp", auth: "none" });
  });

  it("adds an OAuth server once its address is put right", async () => {
    const host = add();
    fillIn(host, { name: "Linear", url: "http://example.com/mcp" });
    pickOauth(host);
    press(host, "mcp-add-save");
    type(field(host, "url"), "https://example.com/mcp");
    press(host, "mcp-add-save");
    await vi.waitFor(() => { expect(calls.addLink).toHaveBeenCalledTimes(1); });
  });
});

describe("Edit", () => {
  it("says a problem when the focus leaves the field, and saves once it is right", async () => {
    const done = vi.fn();
    const host = edit(done);
    const url = field(host, "url");
    type(url, "ftp://mcp.linear.app/mcp");
    leave(url);
    expect(note(url)).toEqual({ text: "Use an address that starts with https://.", error: true });
    type(url, "https://mcp.linear.app/v2");
    expect(note(url).error).toBe(false);
    leave(url);
    expect(note(url).error).toBe(false);
    press(host, "mcp-edit-save");
    await vi.waitFor(() => { expect(done).toHaveBeenCalledTimes(1); });
    expect(calls.updateLink).toHaveBeenCalledWith(expect.objectContaining({ id: "linear", url: "https://mcp.linear.app/v2" }));
  });
});
