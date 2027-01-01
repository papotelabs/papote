// @vitest-environment jsdom
// Settings › MCP servers' forms left half typed (ui/settings/mcp/mcpKept.ts): the Add page's fields
// and a link's Edit form come back as typed, the Edit form open, until added, saved or cancelled; a
// draft of Edit shows on its own link only; the token and the header value never reach storage.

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

import { flushPending } from "../src/state/keptCells";
import { resetHeldFields } from "../src/ui/settings/formDrafts";
import { McpAdd } from "../src/ui/settings/mcp/McpAdd";
import { McpEdit } from "../src/ui/settings/mcp/McpEdit";
import { mcpEditDraft } from "../src/ui/settings/mcp/mcpKept";
import { resetKept } from "./keptReset";

const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
let dispose: (() => void) | undefined;
const unmount = () => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; };
afterEach(() => { unmount(); vi.clearAllMocks(); resetKept(); });

function mount(draw: () => unknown): HTMLElement {
  unmount();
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
  el.value = text;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const press = (host: HTMLElement, action: string) => { host.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)?.click(); };
const pick = (host: HTMLElement, auth: string) => { host.querySelector<HTMLInputElement>(`input[type="radio"][value="${auth}"]`)?.click(); };
/** A secret-looking value, made at run time. */
const secretValue = () => ["kept", "test", "secret", String(Math.random()).slice(2)].join("-");
/** Whether storage holds `text` anywhere, its keys or its values. */
const stored = (text: string) => Object.entries(localStorage).some(([k, v]) => k.includes(text) || String(v).includes(text));

const link = (id: string, name: string, auth = "none") => ({
  id, name, url: `https://${id}.example/mcp`, auth, headerName: null, clientId: null, localAddress: null,
  callTimeoutSeconds: 60, secrets: { token: false, header: false, oauth: false }, tools: [], faults: [], on: [], status: { state: "connected" }, checkedAt: null, protocol: null,
}) as unknown as McpLinkView;
const add = () => mount(() => createComponent(McpAdd, { snapshot, taken: [] }));
const edit = (l: McpLinkView, onDone = () => undefined) => mount(() => createComponent(McpEdit, { link: l, workspaceName: "Dev", onDone }));

describe("the Add page", () => {
  it("comes back as typed, never with its token, and empty once cancelled", () => {
    let host = add();
    type(field(host, "name"), "Docs");
    type(field(host, "url"), "https://docs.example/mcp");
    pick(host, "bearer");
    const secret = secretValue();
    type(field(host, "secret"), secret);
    flushPending();
    expect(stored(secret)).toBe(false);
    host = add();
    expect(field(host, "name").value).toBe("Docs");
    expect(field(host, "id").value).toBe("docs");
    expect(field(host, "url").value).toBe("https://docs.example/mcp");
    expect(field(host, "secret").value).toBe("");
    press(host, "mcp-add-cancel");
    host = add();
    expect(field(host, "name").value).toBe("");
  });

  it("keeps a header's name but never its value", () => {
    const host = add();
    pick(host, "header");
    type(field(host, "header-name"), "X-Api-Key");
    const secret = secretValue();
    type(field(host, "secret"), secret);
    flushPending();
    expect(stored("X-Api-Key")).toBe(true);
    expect(stored(secret)).toBe(false);
  });
});

describe("a link's Edit form", () => {
  it("comes back as typed on its own link, never on another, and goes once saved", async () => {
    const linear = link("linear", "Linear", "bearer");
    let host = edit(linear);
    type(field(host, "name"), "Linear, renamed");
    const secret = secretValue();
    type(field(host, "secret"), secret);
    flushPending();
    expect(stored(secret)).toBe(false);
    expect(mcpEditDraft.get("link")).toBe("linear");
    host = edit(link("docs", "Docs"));
    expect(field(host, "name").value).toBe("Docs");
    host = edit(linear);
    expect(field(host, "name").value).toBe("Linear, renamed");
    press(host, "mcp-edit-save");
    await vi.waitFor(() => { expect(calls.updateLink).toHaveBeenCalled(); });
    await vi.waitFor(() => { expect(mcpEditDraft.get("link")).toBe(""); });
    host = edit(linear);
    expect(field(host, "name").value).toBe("Linear");
  });

  it("keeps nothing when the fields are back to the link's", () => {
    const linear = link("linear", "Linear");
    const host = edit(linear);
    type(field(host, "name"), "Other");
    type(field(host, "name"), "Linear");
    expect(mcpEditDraft.held()).toBe(false);
  });
});

/** An address carrying `marker` as a password, or in its query. */
const withPassword = (marker: string) => ["https://me:", marker, "@docs.example/mcp"].join("");
const withQuery = (marker: string) => ["https://docs.example/mcp?api_key=", marker].join("");

describe("an address with a credential in it", () => {
  it("never reaches storage from the Add page, is held while the app runs, and comes back empty after a reload", () => {
    let host = add();
    type(field(host, "name"), "Docs");
    type(field(host, "url"), "https://docs.example/mcp");
    flushPending();
    expect(stored("docs.example")).toBe(true);
    let last = "";
    for (const address of [withPassword, withQuery]) {
      const marker = secretValue();
      last = address(marker);
      type(field(host, "url"), last);
      expect(field(host, "url").value.includes(marker)).toBe(true);
      flushPending();
      expect(stored(marker)).toBe(false);
      expect(stored("docs.example")).toBe(false);
    }
    host = add();
    expect(field(host, "url").value === last).toBe(true);
    resetHeldFields();
    host = add();
    expect(field(host, "name").value).toBe("Docs");
    expect(field(host, "url").value).toBe("");
  });

  it("never reaches storage from a link's Edit form, which comes back with the saved address after a reload", () => {
    const linear = link("linear", "Linear");
    let host = edit(linear);
    type(field(host, "name"), "Linear, renamed");
    for (const address of [withPassword, withQuery]) {
      const marker = secretValue();
      type(field(host, "url"), address(marker));
      flushPending();
      expect(stored(marker)).toBe(false);
    }
    resetHeldFields();
    host = edit(linear);
    expect(field(host, "name").value).toBe("Linear, renamed");
    expect(field(host, "url").value).toBe("https://linear.example/mcp");
  });
});
