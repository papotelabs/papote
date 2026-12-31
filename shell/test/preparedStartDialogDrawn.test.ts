// @vitest-environment jsdom
// The Start dialog, drawn (mockups 2, 2b): one control per input kind, the preview from the core
// with its values marked, the missing env variable asking for a value for this start only, the
// template's error and its line, the warning naming the env values that go to the model; Start
// calls `prepared.start` and opens the conversation; Test start has no Start button.

import type { PreparedPreset } from "@bindings/PreparedPreset";
import type { PreparedRunParams } from "@bindings/PreparedRunParams";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const h = vi.hoisted(() => ({
  render: vi.fn<(p: unknown) => Promise<unknown>>(),
  start: vi.fn<(p: unknown) => Promise<{ conversation: string }>>(),
  navigated: [] as string[],
}));

vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, {
    request: (method: string, params: unknown) => (method === "prepared.render" ? h.render(params) : h.start(params)),
  });
  return real;
});
vi.mock("../src/state/preparedNotes", () => ({ requestComposerFocus: () => undefined }));
vi.mock("../src/state/router", () => ({
  navigate: (to: string) => { h.navigated.push(to); },
  route: () => ({ name: "home" }),
  withConversation: (c: string) => `/?c=${c}`,
  workspaceParam: () => null,
  settingsHref: (page: string, ws: string) => `/settings/${page}?ws=${ws}`,
}));

const { render } = await import("solid-js/web");
const { createComponent } = await import("solid-js");
const { StartDialog } = await import("../src/ui/prepared/StartDialog");
const { closeStartDialog, openStartDialog } = await import("../src/state/preparedDialog");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  closeStartDialog();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  h.render.mockReset();
  h.start.mockReset();
  h.navigated.length = 0;
});

const preset: PreparedPreset = {
  id: "own.1", plugin: "own", place: "new-menu", places: ["new-menu"], title: "Review ticket", prompt: "x", syntax: "jinja",
  inputs: [
    { name: "ticket", label: "Ticket", type: "text", required: true, default: "PAP-482" },
    { name: "depth", label: "Depth", type: "choice", choices: ["quick", "full"], default: "full" },
    { name: "urgent", label: "Urgent", type: "bool", default: true },
    { name: "files", label: "Files", type: "list", default: ["a.ts"] },
    { name: "notes", label: "Notes", type: "multi" },
  ],
  needsDialog: true, needs: [], priority: 0, hidden: false, edited: false, missing: [], choice: { agent: "claude", model: "sonnet" },
};

function open(test = false, over: Partial<PreparedPreset> = {}) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(StartDialog, {}), host);
  openStartDialog({ workspace: "dev", preset: { ...preset, ...over }, place: "new-menu", facts: { workspace: "dev", plugin: "own" }, test });
}

const rendered = (text: string, env: { name: string; set: boolean }[] = []) => ({ status: "rendered", text, env, papote: {}, inputs: [] });
const start = () => document.querySelector<HTMLButtonElement>('[data-action="start-prepared"]');
const preview = () => document.querySelector('[data-part="preview"]');
const input = (name: string) => document.querySelector<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>(`[data-input="${name}"]`);

describe("the Start dialog", () => {
  it("draws a control for each kind of input and the preview marked by source; Start sends and opens the conversation", async () => {
    h.render.mockResolvedValue(rendered("Review PAP-482 now", [{ name: "GITHUB_USER", set: true }]));
    h.start.mockResolvedValue({ conversation: "c_9" });
    open();
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("Review PAP-482 now"); });
    expect(input("ticket")?.tagName).toBe("INPUT");
    expect(input("notes")?.tagName).toBe("TEXTAREA");
    expect(input("files")?.tagName).toBe("TEXTAREA");
    expect((input("files") as HTMLTextAreaElement).value).toBe("a.ts");
    expect(input("depth")?.tagName).toBe("SELECT");
    expect(document.querySelector('[data-input="urgent"]')?.getAttribute("aria-checked")).toBe("true");
    expect(document.querySelector('[data-part="send-warning"]')?.textContent).toContain("GITHUB_USER goes to claude · sonnet");
    expect(document.querySelector('[data-part="send-warning"]')?.textContent).toContain("with 1 value from your machine");
    expect(preview()?.textContent).toContain("Blue: from your machine");
    await vi.waitFor(() => { expect(start()?.disabled).toBe(false); });
    start()?.click();
    await vi.waitFor(() => { expect(h.navigated).toEqual(["/?c=c_9"]); });
    const sent = h.start.mock.calls[0]?.[0] as PreparedRunParams;
    expect(sent).toMatchObject({ workspace: "dev", preset: "own.1", place: "new-menu" });
    expect(sent.inputs).toMatchObject({ ticket: "PAP-482", files: ["a.ts"] });
    expect(document.querySelector('[data-dialog="prepared-start"]')).toBeNull();
  });

  it("re-renders with what the person types, after a pause, and keeps Start off while a required input is empty", async () => {
    h.render.mockImplementation((p) => Promise.resolve(rendered(`T ${String((p as PreparedRunParams).inputs?.["ticket"])}`)));
    open();
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("T PAP-482"); });
    const ticket = input("ticket") as HTMLInputElement;
    ticket.value = "PAP-1";
    ticket.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("T PAP-1"); });
    ticket.value = "";
    ticket.dispatchEvent(new InputEvent("input", { bubbles: true }));
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("Fill in the required inputs"); });
    expect(start()?.disabled).toBe(true);
  });

  it("asks for a value for this start only when an env variable is missing (2b), Start off until then", async () => {
    h.render.mockImplementation((p) => {
      const given = (p as PreparedRunParams).env ?? {};
      const missingEnv = ["GITHUB_USER", "GITHUB_ORG"].filter((n) => given[n] === undefined);
      return Promise.resolve(missingEnv.length > 0
        ? { status: "failed", line: 1, message: `env.${missingEnv[0] ?? ""} is not set on this machine`, missingEnv }
        : rendered("Hi me at co", [{ name: "GITHUB_USER", set: false }, { name: "GITHUB_ORG", set: false }]));
    });
    open();
    // Every missing name gets its own field, read from the core's list.
    await vi.waitFor(() => { expect(document.querySelector('[data-env="GITHUB_ORG"]')?.textContent).toContain("GITHUB_ORG is not set on this machine"); });
    expect(document.querySelector('[data-env="GITHUB_USER"]')?.textContent).toContain("GITHUB_USER is not set on this machine");
    expect(preview()?.textContent).toContain("Line 1: env.GITHUB_USER is not set");
    expect(start()?.disabled).toBe(true);
    const give = (name: string, text: string) => {
      const value = document.querySelector<HTMLInputElement>(`[data-env-value="${name}"]`);
      if (value) value.value = text;
      value?.dispatchEvent(new InputEvent("input", { bubbles: true }));
    };
    give("GITHUB_USER", "me");
    await vi.waitFor(() => { expect(document.querySelector('[data-env="GITHUB_USER"]')?.getAttribute("data-env-state")).toBe("oneoff"); });
    expect(start()?.disabled).toBe(true);
    give("GITHUB_ORG", "co");
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("Hi me at co"); });
    expect(document.querySelector('[data-env="GITHUB_ORG"]')?.getAttribute("data-env-state")).toBe("oneoff");
    await vi.waitFor(() => { expect(start()?.disabled).toBe(false); });
  });

  it("renders the editor's draft in draft mode, labelled a test, and never starts", async () => {
    h.render.mockResolvedValue(rendered("Hi draft"));
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(StartDialog, {}), host);
    openStartDialog({
      workspace: "dev", preset: { ...preset, inputs: [] }, place: "new-menu", facts: { workspace: "dev", plugin: "own" },
      test: true, draft: { prompt: "Hi {{ papote.workspace }}", places: ["new-menu"] },
    });
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("Hi draft"); });
    expect(h.render.mock.calls[0]?.[0]).toMatchObject({ draft: { prompt: "Hi {{ papote.workspace }}" } });
    expect((h.render.mock.calls[0]?.[0] as PreparedRunParams).preset).toBeUndefined();
    expect(start()).toBeNull();
    expect(document.querySelector('[data-part="send-warning"]')?.textContent).toContain("nothing is sent");
    expect(h.start).not.toHaveBeenCalled();
  });

  it("says the template's error with its line, and a refusal of the socket", async () => {
    h.render.mockResolvedValueOnce({ status: "failed", line: 4, message: "unexpected end of template" });
    open();
    await vi.waitFor(() => { expect(document.querySelector('[data-part="render-error"]')?.textContent).toContain("Line 4: unexpected end of template"); });
    expect(start()?.disabled).toBe(true);
    closeStartDialog();
    h.render.mockRejectedValueOnce(new Error("offline"));
    openStartDialog({ workspace: "dev", preset, place: "new-menu", facts: {}, test: false });
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("Could not ask Papote to render it: offline"); });
  });

  it("is a test with no Start button when the editor opened it, and says nothing is sent", async () => {
    h.render.mockResolvedValue(rendered("Hi"));
    open(true, { inputs: [] });
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("Hi"); });
    expect(start()).toBeNull();
    expect(document.querySelector('[data-part="send-warning"]')?.textContent).toContain("nothing is sent");
    expect(document.querySelector('[data-action="cancel-start"]')?.textContent).toBe("Close");
  });

  it("goes to Settings from its link, closing itself", async () => {
    h.render.mockResolvedValue(rendered("Hi"));
    open(false, { inputs: [] });
    await vi.waitFor(() => { expect(preview()?.textContent).toContain("Hi"); });
    document.querySelector<HTMLButtonElement>('[data-action="edit-prepared"]')?.click();
    expect(h.navigated).toEqual(["/settings/workspace/prepared-conversations?ws=dev"]);
    expect(document.querySelector('[data-dialog="prepared-start"]')).toBeNull();
  });
});
