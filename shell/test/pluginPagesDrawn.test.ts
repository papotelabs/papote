// @vitest-environment jsdom
// Settings › Plugins, drawn: a list setting of choices as ticks and Reset to default naming the
// setting and saying the default; a description's code span; a secret shown by its title in What
// it may touch and in the Add dialog's request list; the Add dialog whose body alone scrolls under
// a fixed title and footer; the empty search's Clear words; What it lends without slot ids; the
// page's head with its tile, description, Open and Remove….

import type { PermissionRow } from "@bindings/PermissionRow";
import type { PluginView } from "@bindings/PluginView";
import type { SettingSchema } from "@bindings/SettingSchema";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { noHandlers } from "./settingRowHandlers";

const h = vi.hoisted((): { snapshot: { plugins: Record<string, unknown> } } => ({ snapshot: { plugins: {} } }));
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  planAdd: () => new Promise(() => undefined),
  usePlugins: () => () => ({ status: "ready", data: h.snapshot, error: null }),
}));

const { pluginBrowser } = await import("../src/state/fs");
const { PermissionLists } = await import("../src/ui/settings/PermissionLists");
const { PluginChangeDialog } = await import("../src/ui/settings/PluginChangeDialog");
const { PluginLends } = await import("../src/ui/settings/PluginLends");
const { PluginPageHead } = await import("../src/ui/settings/PluginPageHead");
const { RequestList } = await import("../src/ui/plugins/RequestList");
const { SearchEmpty } = await import("../src/ui/settings/MarketplaceEmpty");
const { SettingRow } = await import("../src/ui/settings/SettingRow");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}

const kinds: SettingSchema = {
  type: "array",
  title: "Process kinds counted",
  description: "An unticked kind is left out; `papote-server` is always watched.",
  items: { type: "string", oneOf: [{ const: "agent", title: "Agent sessions" }, { const: "lsp", title: "Language servers" }] },
  default: ["agent", "lsp"],
};

function row(schema: SettingSchema, draft: string[] | string, onSet = vi.fn(), overridden = false): HTMLElement {
  return mount(() => createComponent(SettingRow, {
    setting: "kinds", schema, draft, overridden, issue: undefined, error: undefined, disabled: false, file: ".papote/plugins/monitor.json",
    browse: { browser: pluginBrowser("dev", "monitor"), folder: null }, ...noHandlers, onSet,
  }));
}

describe("a plugin setting's row", () => {
  it("ticks each choice of a list by its title, in a wide block, and saves in the schema's order at once", () => {
    const onSet = vi.fn();
    const host = row(kinds, ['"lsp"'], onSet);
    const boxes = Array.from(host.querySelectorAll<HTMLInputElement>('[data-choices="kinds"] input[type=checkbox]'));
    expect(boxes.map((b) => b.closest("label")?.textContent)).toEqual(["Agent sessions", "Language servers"]);
    expect(boxes.map((b) => b.checked)).toEqual([false, true]);
    boxes[0]?.click();
    expect(onSet).toHaveBeenCalledWith(['"agent"', '"lsp"']);
    // The description's code span is drawn as code; no "Default:" follows it.
    const hint = host.querySelector("#ps-kinds-hint");
    expect(hint?.querySelector("code")?.textContent).toBe("papote-server");
    expect(hint?.textContent).not.toContain("Default");
  });

  it("shows a value of the file that is no choice, ticked, rather than dropping it", () => {
    const host = row(kinds, ['"agent"', '"gone"']);
    const stray = host.querySelector<HTMLInputElement>("[data-stray] ");
    expect(stray?.checked).toBe(true);
    expect(stray?.closest("label")?.textContent).toContain('"gone" (not one of the choices');
  });

  it("names Reset to default with the setting, and its tooltip says the default in words", () => {
    const host = row({ type: "boolean", title: "Notify", default: true }, "", vi.fn(), true);
    const reset = host.querySelector<HTMLButtonElement>('[data-action="reset-setting"]');
    expect(reset?.getAttribute("aria-label")).toBe("Reset to default: Notify");
    expect(reset?.textContent).toBe("Reset to default");
    const tip = document.getElementById(reset?.getAttribute("aria-describedby") ?? "");
    expect(tip?.textContent).toBe("Default: On");
  });

  it("gives a kind not drawn yet a line of its own, its label not squeezed", () => {
    const host = row({ type: "array", title: "Pairs", items: { type: "array" } }, []);
    const note = host.querySelector('[data-setting="kinds"]');
    expect(note?.textContent).toContain("cannot be edited here yet");
    expect(note?.querySelector(":scope > b, :scope > div > b")?.textContent).toBe("Pairs");
  });
});

const secretRow: PermissionRow = { item: "secret:email/imap1Password", says: "Uses the secret `email/imap1Password`", size: "medium", origin: { by: "requested" } };
const gitRow: PermissionRow = { item: "program:git", says: "Runs `git` as you", size: "large", origin: { by: "requested" } };

describe("What it may touch", () => {
  it("shows a secret by its title, its item under it, and draws code spans", () => {
    const host = mount(() => createComponent(PermissionLists, {
      view: { granted: [secretRow, gitRow], blocked: [], available: [] },
      busy: false,
      none: "none",
      onChange: () => undefined,
      titleOf: (item: string) => (item === secretRow.item ? "IMAP server 1: password" : null),
    }));
    const secret = host.querySelector(`[data-granted="${secretRow.item}"]`);
    expect(secret?.querySelector("b")?.textContent).toBe("IMAP server 1: password");
    expect(secret?.textContent).toContain("Uses the secret “IMAP server 1: password”");
    expect(secret?.textContent).toContain(secretRow.item);
    expect(secret?.querySelector('[data-action="block"]')?.getAttribute("aria-label")).toBe("Block IMAP server 1: password");
    const git = host.querySelector('[data-granted="program:git"]');
    expect(git?.querySelector("code")?.textContent).toBe("git");
    expect(git?.textContent).not.toContain("`");
  });
});

describe("the Add dialog's request list", () => {
  it("names a secret by its label, draws code spans, and ticks", () => {
    const onToggle = vi.fn();
    const host = mount(() => createComponent(RequestList, {
      plugin: "email",
      requests: [
        { item: "secret:email/imap1Password", words: "Uses the secret `email/imap1Password`", size: "medium", glob: false },
        { item: "program:git", words: "Runs `git` as you", size: "large", glob: false },
      ],
      onToggle,
      secretTitles: { imap1Password: "IMAP server 1: password" },
    }));
    const labels = Array.from(host.querySelectorAll("label"), (l) => l.textContent);
    expect(labels).toEqual(["Uses the secret “IMAP server 1: password”", "Runs git as you"]);
    expect(host.querySelector('[data-request="program:git"] code')?.textContent).toBe("git");
    host.querySelector<HTMLInputElement>('[data-request="program:git"] input')?.click();
    expect(onToggle).toHaveBeenCalledWith("program:git", false);
  });
});

const change = (mode: "add" | "remove") => ({ mode, workspace: "dev", workspaceName: "Dev", plugin: "security", name: "Security", nameOf: (id: string) => id });

describe("the Add and Remove dialog", () => {
  it("keeps its title and footer put, the body alone scrolling, at one height while the plan loads", () => {
    mount(() => createComponent(PluginChangeDialog, { change: change("add"), onClose: () => undefined }));
    const dialog = document.querySelector<HTMLDialogElement>('[data-dialog="plugin-add"]');
    expect(dialog?.className).toContain("block-[min(44rem");
    const body = dialog?.querySelector('[data-part="plan-body"]');
    expect(body?.className).toContain("overflow-y-auto");
    const confirm = dialog?.querySelector<HTMLButtonElement>('[data-action="confirm-add"]');
    expect(confirm?.closest(".ui-dialog-foot")).not.toBeNull();
    expect(body?.contains(confirm ?? null)).toBe(false);
    expect(confirm?.disabled).toBe(true);
  });

  it("stays compact for a removal", () => {
    mount(() => createComponent(PluginChangeDialog, { change: change("remove"), onClose: () => undefined }));
    const dialog = document.querySelector<HTMLDialogElement>('[data-dialog="plugin-remove"]');
    expect(dialog?.className).not.toContain("block-[min(44rem");
    expect(dialog?.querySelector('[data-action="confirm-remove"]')?.closest(".ui-dialog-foot")).not.toBeNull();
  });
});

describe("a search that matches nothing", () => {
  it("says Clear filters when only filters narrow, and its link has no box before the full stop", () => {
    const host = mount(() => createComponent(SearchEmpty, {
      query: "", searched: "Searched local folders.", skipped: "Change which sources are searched in", onOpenSources: () => undefined, clearLabel: "Clear filters", onClear: () => undefined,
    }));
    expect(Array.from(host.querySelectorAll("button"), (b) => b.textContent)).toContain("Clear filters");
    expect(host.querySelector('[data-action="open-sources"]')?.className).toContain("px-0!");
  });
});

describe("What it lends", () => {
  it("names each part in words, without a slot id, another plugin's slot by its name", () => {
    const details = { status: "ready", details: { adds: { slots: [{ slot: "dashboard.panel", count: 5, names: ["CPU"] }, { slot: "demo.face", count: 1, names: [] }], tools: ["disk"], agents: [], settings: 3, offers: [] } } };
    const host = mount(() => createComponent(PluginLends, {
      details: details as never, name: "Monitor", workspaceName: "Dev", nameOf: (id: string) => (id === "demo" ? "Demo" : null), onRetry: () => undefined,
    }));
    const text = host.textContent;
    expect(text).toContain("5 Dashboard panels");
    expect(text).toContain("An entry for Demo");
    expect(text).not.toMatch(/dashboard\.panel|demo\.face|\btools\b(?! for)/);
  });
});

describe("a plugin page's head", () => {
  const monitor = { id: "monitor", name: "Monitor", version: "1.2.0", description: "Watches `papote-server`.", added: { permissions: {} }, requiredBy: [], tabs: [{ id: "monitor", title: "Monitor" }], state: "running" };
  const snapshot = { workspace: { slug: "dev", name: "Dev", settings: { pluginIdleMinutes: 10 } } } as unknown as WorkspaceSnapshot;

  it("shows the tile, the whole description, Open and Remove… while added", () => {
    h.snapshot = { plugins: { monitor } };
    const host = mount(() => createComponent(PluginPageHead, { plugin: "monitor", snapshot, view: monitor as unknown as PluginView, name: "Monitor" }));
    expect(host.querySelector('[data-part="plugin-description"] code')?.textContent).toBe("papote-server");
    expect(host.querySelector('[data-action="open-plugin"]')?.getAttribute("href")).toContain("/w/dev/monitor");
    expect(host.querySelector('[data-action="remove-plugin"]')).not.toBeNull();
    expect(host.querySelector('[role="group"]')?.getAttribute("aria-label")).toBe("Actions for Monitor");
  });

  it("offers neither once it is not added", () => {
    const gone = { ...monitor, added: null };
    h.snapshot = { plugins: { monitor: gone } };
    const host = mount(() => createComponent(PluginPageHead, { plugin: "monitor", snapshot, view: gone as unknown as PluginView, name: "Monitor" }));
    expect(host.querySelector('[data-action="open-plugin"], [data-action="remove-plugin"]')).toBeNull();
  });
});
