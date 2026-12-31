// @vitest-environment jsdom
// The Start dialog drawn (ui/prepared/StartDialog.tsx, StartInputs.tsx, StartPreview.tsx; mockups
// 2 and 2b): one control per input by type, the setup badge with no approval level, the preview's
// values marked by source in words too, the legend, the warning naming the env values and where
// they go, a missing env variable's one-off field, Start on only for a rendered preview, Ctrl+Enter
// starting, Enter in a text area left alone, Cancel, Edit, and Test start with no way to send.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PreparedRenderResult, PreparedStartResult } from "../src/api/preparedWire";
import { RpcFailure, codes } from "../src/api/rpc";
import type { StartDialogRequest } from "../src/state/preparedDialog";
import type { StartDeps } from "../src/ui/prepared/startModel";
import { presetFixture } from "./preparedFixtures";

interface Held {
  navigated: string[];
  /** Frames a workspace's panel, or none (Home); set by the router's mock. */
  frame: (ws: string | null) => void;
}
const h = vi.hoisted((): Held => ({ navigated: [], frame: () => { /* set by the mock */ } }));
vi.mock("../src/state/router", async (importOriginal) => {
  const { createSignal } = await import("solid-js");
  const [framed, setFramed] = createSignal<string | null>(null);
  h.frame = (ws) => { setFramed(ws); };
  return {
    ...(await importOriginal<object>()),
    navigate: (to: string) => { h.navigated.push(to); },
    framedWorkspace: framed,
  };
});

const { StartDialog, StartDialogHost } = await import("../src/ui/prepared/StartDialog");
const { openStartDialog, presetEditRequest, startDialog, takePresetEdit, closeStartDialog } = await import("../src/state/preparedDialog");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  closeStartDialog();
  takePresetEdit("dev");
  h.navigated.length = 0;
  h.frame(null);
  document.body.innerHTML = "";
});

const RENDERED: PreparedRenderResult = {
  status: "rendered",
  text: "Hi, I am sb. Review PAP-1 on main.",
  env: [{ name: "GITHUB_USER", set: true }],
  papote: { branch: "main" },
  inputs: ["ticket"],
  parts: [
    { text: "Hi, I am " }, { text: "sb", from: "env", name: "GITHUB_USER" }, { text: ". Review " },
    { text: "PAP-1", from: "input", name: "ticket" }, { text: " on " }, { text: "main", from: "papote", name: "branch" }, { text: "." },
  ],
  at: "T1",
  missingInputs: [],
};

function deps(render: () => Promise<PreparedRenderResult>, start = vi.fn<(p: unknown) => Promise<PreparedStartResult>>()): StartDeps & { start: typeof start } {
  return { render: vi.fn(render), start, opened: vi.fn(), lost: vi.fn() };
}

const request = (over: Partial<StartDialogRequest> = {}): StartDialogRequest => ({
  workspace: "dev",
  place: "new-menu",
  facts: {},
  preset: presetFixture("own.1", {
    title: "Review ticket",
    places: ["new-menu"],
    choice: { agent: "claude", model: "sonnet", effort: "medium", approvalMode: "never" },
    inputs: [
      { name: "ticket", label: "Ticket", type: "text", required: true, default: "PAP-1" },
      { name: "depth", label: "Depth", type: "choice", choices: ["quick", "full"], default: "full" },
      { name: "urgent", label: "Urgent", type: "bool" },
      { name: "files", label: "Files", type: "list" },
      { name: "notes", label: "Notes", type: "multi" },
    ],
  }),
  ...over,
});

function mount(req: StartDialogRequest, d: StartDeps) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(StartDialog, { open: { key: 1, request: req }, deps: d }), host);
}

const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const startButton = () => document.querySelector<HTMLButtonElement>('[data-action="start-prepared"]');
const startOn = () => startButton()?.disabled === false && startButton()?.getAttribute("aria-disabled") !== "true";

describe("the Start dialog", () => {
  it("draws a control per input, the setup with no approval level, and the preview marked by source", async () => {
    mount(request(), deps(() => Promise.resolve(RENDERED)));
    expect(q('[data-dialog="prepared-start"] h2')?.textContent).toBe("Review ticket");
    expect(q('[data-part="start-setup"]')?.textContent).toBe("Setup: claude · sonnet · medium effort");
    expect(document.querySelector<HTMLInputElement>('input[data-input="ticket"]')?.value).toBe("PAP-1");
    expect(q('[data-part="start-inputs"]')?.textContent).toContain("Ticket (required)");
    expect(q('input[data-input="ticket"]')?.getAttribute("aria-required")).toBe("true");
    expect(document.querySelector<HTMLSelectElement>('select[data-input="depth"]')?.value).toBe("full");
    expect(q('[data-input="urgent"]')?.getAttribute("role")).toBe("switch");
    expect(q('textarea[data-input="files"]')).not.toBeNull();
    expect(q('[data-part="start-inputs"]')?.textContent).toContain("Files (one per line)");
    await vi.waitFor(() => { expect(q('[data-part="preview-text"]')?.textContent).toContain("PAP-1"); });
    const preview = q('[data-part="preview-text"]');
    expect(preview?.querySelector('[data-from="env"]')?.textContent).toBe("from your machine, GITHUB_USER: sb");
    expect(preview?.querySelector('[data-from="input"] .sr-only')?.textContent).toBe("your input, ticket: ");
    expect(preview?.querySelector('[data-from="papote"]')?.textContent).toContain("main");
    expect(document.body.textContent).toContain("Your input");
    const warning = q('[data-part="env-warning"]')?.textContent ?? "";
    expect(warning).toContain("with 1 value from your machine");
    expect(warning).toContain("GITHUB_USER = sb goes to sonnet.");
    expect(document.body.textContent).not.toMatch(/approval/i);
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
  });

  it("starts on Ctrl+Enter, sends what was shown, and leaves Enter in a text area alone", async () => {
    const start = vi.fn<(p: unknown) => Promise<PreparedStartResult>>().mockResolvedValue({ status: "started", conversation: "c_1" });
    const d = deps(() => Promise.resolve(RENDERED), start);
    mount(request(), d);
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
    const notes = document.querySelector<HTMLTextAreaElement>('textarea[data-input="notes"]');
    notes?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    expect(start).not.toHaveBeenCalled();
    notes?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true }));
    expect(start).toHaveBeenCalledTimes(1);
    expect(start.mock.calls[0]?.[0]).toMatchObject({ expect: RENDERED.text, at: "T1", preset: "own.1" });
    await vi.waitFor(() => { expect(d.opened).toHaveBeenCalledWith("c_1", "dev"); });
  });

  it("keeps Start off while a required input is empty", async () => {
    mount(request(), deps(() => Promise.resolve({ ...RENDERED, missingInputs: ["ticket"] })));
    const ticket = document.querySelector<HTMLInputElement>('input[data-input="ticket"]');
    if (ticket) {
      ticket.value = "";
      ticket.dispatchEvent(new InputEvent("input", { bubbles: true }));
    }
    await vi.waitFor(() => { expect(q('[data-part="start-off"]')?.textContent).toBe("Start is off until Ticket has a value."); });
    expect(startOn()).toBe(false);
  });

  it("shows a missing env variable with a value for this start only, and Start off", async () => {
    const failed: PreparedRenderResult = {
      status: "failed", line: 1, message: "env.GITHUB_USER is undefined", missingEnv: ["GITHUB_USER"], missingInputs: [],
      parts: [{ text: "Hi, I am " }, { text: "", from: "env", name: "GITHUB_USER", missing: true }],
    };
    const d = deps(() => Promise.resolve(failed));
    mount(request(), d);
    await vi.waitFor(() => { expect(q('[data-part="env-missing"]')).not.toBeNull(); });
    const panel = q('[data-part="env-missing"]')?.textContent ?? "";
    expect(panel).toContain("GITHUB_USER is not set on this machine");
    expect(panel).toContain("Line 1 of the template uses {{ env.GITHUB_USER }}");
    expect(q('[data-missing]')?.textContent).toContain("env.GITHUB_USER: undefined");
    expect(q('[data-part="start-off"]')?.textContent).toBe("Start is off until the variable has a value.");
    expect(startOn()).toBe(false);
    expect(document.querySelector<HTMLInputElement>('input[data-env-once="GITHUB_USER"]')?.getAttribute("autocomplete")).toBe("off");
  });

  it("says a failed template on its error line", async () => {
    mount(request(), deps(() => Promise.resolve({ status: "failed", line: 3, message: "unknown filter", missingEnv: [], missingInputs: [], parts: [] })));
    await vi.waitFor(() => { expect(q('[data-part="start-off"]')?.textContent).toBe("Line 3: unknown filter"); });
  });

  it("asks Settings to edit the preset, and Cancel closes", async () => {
    openStartDialog(request());
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(StartDialogHost, {}), host);
    await vi.waitFor(() => { expect(q('[data-action="edit-prepared"]')).not.toBeNull(); });
    document.querySelector<HTMLButtonElement>('[data-action="edit-prepared"]')?.click();
    expect(presetEditRequest()).toEqual({ workspace: "dev", preset: "own.1" });
    expect(h.navigated).toEqual(["/settings/workspace/prepared-conversations?ws=dev"]);
    expect(startDialog()).toBeNull();
    expect(takePresetEdit("other")).toBeNull();
    expect(takePresetEdit("dev")).toBe("own.1");
    expect(takePresetEdit("dev")).toBeNull();
    openStartDialog(request());
    await vi.waitFor(() => { expect(q('[data-action="cancel-start"]')).not.toBeNull(); });
    document.querySelector<HTMLButtonElement>('[data-action="cancel-start"]')?.click();
    expect(startDialog()).toBeNull();
  });

  it("is Test start with a draft: titled so, real values, no Start and no Edit", async () => {
    const d = deps(() => Promise.resolve(RENDERED));
    mount(request({ draft: { title: "Draft title", inputs: [] } }), d);
    expect(q('[data-dialog="prepared-start"] h2')?.textContent).toBe("Test start: Draft title");
    expect(q("[data-test-start]")).not.toBeNull();
    expect(startButton()).toBeNull();
    expect(q('[data-action="edit-prepared"]')).toBeNull();
    expect(q('[data-action="cancel-start"]')?.textContent).toBe("Close");
    await vi.waitFor(() => { expect(d.render).toHaveBeenCalledWith(expect.objectContaining({ draft: { title: "Draft title", inputs: [] } })); });
  });
});

describe("what the Start dialog warns of", () => {
  it("names every env value the message holds, a filtered one as used, and none the machine lacks", async () => {
    const result: PreparedRenderResult = {
      ...RENDERED,
      env: [{ name: "GITHUB_USER", set: true }, { name: "GH_TOKEN", set: true }, { name: "EDITOR", set: false }],
      // `{{ env.GH_TOKEN | trim }}`: printed, with no part source; EDITOR fell to its default.
      parts: [...RENDERED.parts, { text: " Token abc." }, { text: " vi", from: "env", name: "EDITOR" }],
    };
    mount(request(), deps(() => Promise.resolve(result)));
    await vi.waitFor(() => { expect(q('[data-part="env-warning"]')).not.toBeNull(); });
    const warning = q('[data-part="env-warning"]')?.textContent ?? "";
    expect(warning).toContain("with 2 values from your machine");
    expect(warning).toContain("GITHUB_USER = sb");
    expect(warning).toContain("GH_TOKEN (its value is used in the message)");
    expect(warning).not.toContain("EDITOR");
  });

  it("names a one-off value as the machine's would be", async () => {
    let call = 0;
    const once: PreparedRenderResult = { ...RENDERED, env: [{ name: "GITHUB_USER", set: false }] };
    const failed: PreparedRenderResult = { status: "failed", message: "missing", missingEnv: ["GITHUB_USER"], missingInputs: [], parts: [] };
    mount(request(), deps(() => Promise.resolve(++call === 1 ? failed : once)));
    await vi.waitFor(() => { expect(q('input[data-env-once="GITHUB_USER"]')).not.toBeNull(); });
    expect(q('[data-part="env-warning"]')).toBeNull();
    const field = document.querySelector<HTMLInputElement>('input[data-env-once="GITHUB_USER"]');
    if (field) {
      field.value = "sb";
      field.dispatchEvent(new InputEvent("input", { bubbles: true }));
    }
    await vi.waitFor(() => { expect(q('[data-part="env-warning"]')?.textContent).toContain("GITHUB_USER = sb"); });
  });

  it("leaves out of the badge and the destination what the workspace lacks, and says what replaces it", async () => {
    const preset = { ...request().preset, missing: [{ field: "model" as const, value: "sonnet" }] };
    mount(request({ preset }), deps(() => Promise.resolve(RENDERED)));
    expect(q('[data-part="start-setup"]')?.textContent).toBe("Setup: claude · medium effort");
    expect(q('[data-part="start-replaced"]')?.textContent).toBe("Model sonnet is not offered here: the workspace's default is used.");
    await vi.waitFor(() => { expect(q('[data-part="env-warning"]')?.textContent).toContain("goes to claude."); });
  });
});

describe("a request of the Start dialog that fails", () => {
  it("offers Retry for a failed render", async () => {
    let call = 0;
    const d = deps(() => (++call === 1 ? Promise.reject(new Error("offline")) : Promise.resolve(RENDERED)));
    mount(request(), d);
    await vi.waitFor(() => { expect(q('[data-part="start-error"]')?.textContent).toBe("offline"); });
    document.querySelector<HTMLButtonElement>('[data-action="retry-render"]')?.click();
    await vi.waitFor(() => { expect(q('[data-part="preview-text"]')?.textContent).toContain("PAP-1"); });
    expect(q('[data-part="start-error"]')).toBeNull();
    expect(q('[data-action="retry-render"]')).toBeNull();
  });

  it("refuses Cancel, Escape and the backdrop while starting", async () => {
    const start = vi.fn<(p: unknown) => Promise<PreparedStartResult>>(() => new Promise<PreparedStartResult>(() => { /* never answers */ }));
    openStartDialog(request());
    const open = startDialog();
    if (open === null) throw new Error("no dialog");
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(StartDialog, { open, deps: deps(() => Promise.resolve(RENDERED), start) }), host);
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
    startButton()?.click();
    expect(start).toHaveBeenCalledTimes(1);
    const cancel = document.querySelector<HTMLButtonElement>('[data-action="cancel-start"]');
    expect(cancel?.disabled === true || cancel?.getAttribute("aria-disabled") === "true").toBe(true);
    cancel?.click();
    const dialog = q('[data-dialog="prepared-start"]');
    dialog?.dispatchEvent(new Event("cancel", { cancelable: true }));
    dialog?.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    dialog?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(startDialog()?.key).toBe(open.key);
  });

  it("keeps Start off after a lost connection and says to look in the list; a refusal turns it back on", async () => {
    const start = vi.fn<(p: unknown) => Promise<PreparedStartResult>>().mockRejectedValueOnce(new RpcFailure({ code: codes.disconnected, message: "closed" }));
    mount(request(), deps(() => Promise.resolve(RENDERED), start));
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
    startButton()?.click();
    await vi.waitFor(() => { expect(q('[data-part="start-unknown"]')?.textContent).toContain("Look in the conversation list."); });
    expect(startOn()).toBe(false);
    dispose?.();
    document.body.innerHTML = "";
    const refused = vi.fn<(p: unknown) => Promise<PreparedStartResult>>().mockRejectedValueOnce(new RpcFailure({ code: codes.invalidParams, message: "no such preset" }));
    mount(request(), deps(() => Promise.resolve(RENDERED), refused));
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
    startButton()?.click();
    await vi.waitFor(() => { expect(q('[data-part="start-error"]')?.textContent).toBe("no such preset"); });
    expect(q('[data-part="start-unknown"]')).toBeNull();
    expect(startOn()).toBe(true);
  });
});

describe("the Start dialog's host", () => {
  it("closes the dialog when another workspace's panel is framed, and keeps it on Home and on its own", async () => {
    h.frame("dev");
    openStartDialog(request());
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(StartDialogHost, {}), host);
    await vi.waitFor(() => { expect(q('[data-dialog="prepared-start"]')).not.toBeNull(); });
    h.frame(null);
    expect(startDialog()).not.toBeNull();
    h.frame("dev");
    expect(startDialog()).not.toBeNull();
    h.frame("other");
    expect(startDialog()).toBeNull();
  });
});
