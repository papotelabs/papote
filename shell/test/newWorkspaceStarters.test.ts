// @vitest-environment jsdom
// The New workspace dialog's starter plugins (ui/workspace/NewWorkspaceDialog.tsx and its steps,
// state/newWorkspaceFlow.ts): Dashboard, Files, Git and Terminal offered, ticked once a folder is set; what
// they ask shown before anything is created; then created and added, each only as shown, with
// what was not added said and retried without creating the workspace again.

import type { AddPlan } from "@bindings/AddPlan";
import type { PluginDetails } from "@bindings/PluginDetails";
import type { Workspace } from "@bindings/Workspace";
import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { STARTER_IDS, details, planOf, planned } from "./starterFixtures";

const h = vi.hoisted(() => ({
  createWorkspace: vi.fn<(name: string, folder: string | null) => Promise<unknown>>(),
  readPluginDetails: vi.fn<(id: string) => Promise<PluginDetails>>(),
  planAdd: vi.fn<(ws: string, id: string) => Promise<AddPlan>>(),
  addPlugin: vi.fn<(ws: string, id: string, plan: AddPlan) => Promise<string[]>>(),
  navigate: vi.fn<(href: string) => void>(),
}));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), createWorkspace: h.createWorkspace }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: h.navigate }));
vi.mock("../src/state/pluginDetails", async (importOriginal) => ({ ...(await importOriginal<object>()), readPluginDetails: h.readPluginDetails }));
vi.mock("../src/state/plugins", async (importOriginal) => ({ ...(await importOriginal<object>()), planAdd: h.planAdd, addPlugin: h.addPlugin }));

const { NewWorkspaceDialog } = await import("../src/ui/workspace/NewWorkspaceDialog");
const { workspaceHref } = await import("../src/state/router");
const { createNewWorkspaceFlow } = await import("../src/state/newWorkspaceFlow");

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
  HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
});
beforeEach(() => {
  h.readPluginDetails.mockImplementation((id) => Promise.resolve(details(id)));
  h.planAdd.mockImplementation((_ws, id) => Promise.resolve(planOf(planned(details(id)))));
  h.addPlugin.mockImplementation((_ws, id) => Promise.resolve([id]));
  h.createWorkspace.mockImplementation((name, folder) => Promise.resolve({ slug: name.toLowerCase(), name, folder }));
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  for (const fn of Object.values(h)) fn.mockReset();
});

function mount() {
  const [open, setOpen] = createSignal(true);
  const onClose = vi.fn(() => { setOpen(false); });
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(NewWorkspaceDialog, { get open() { return open(); }, onClose }), host);
  return { host, onClose, setOpen };
}

function need(host: ParentNode, selector: string): HTMLElement {
  const el = host.querySelector(selector);
  if (!(el instanceof HTMLElement)) throw new Error(`nothing at ${selector}`);
  return el;
}
function input(host: ParentNode, selector: string): HTMLInputElement {
  const el = host.querySelector(selector);
  if (!(el instanceof HTMLInputElement)) throw new Error(`no input at ${selector}`);
  return el;
}
function typeIn(host: ParentNode, selector: string, text: string): void {
  const el = input(host, selector);
  el.value = text;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const row = (host: ParentNode, id: string) => need(host, `[data-starter="${id}"]`);
const box = (host: ParentNode, id: string) => input(row(host, id), 'input[type="checkbox"]');
const step = (host: ParentNode) => need(host, '[data-dialog="new-workspace"]').dataset.step;
const press = (host: ParentNode, action: string) => { need(host, `[data-action="${action}"]`).click(); };
async function settled(host: ParentNode): Promise<void> {
  await vi.waitFor(() => { for (const id of STARTER_IDS) expect(row(host, id).dataset.state).not.toBe("checking"); });
}
/** Step 1 filled, its starters read, Continue pressed: step 2 shows. */
async function onStep2(folder = "C:\\pizza") {
  const m = mount();
  typeIn(m.host, '[data-field="workspace-name"]', "Diet");
  typeIn(m.host, 'input[name="folder"]', folder);
  await settled(m.host);
  press(m.host, "create-workspace");
  await vi.waitFor(() => { expect(step(m.host)).toBe("asks"); });
  return m;
}

describe("step 1: Start with", () => {
  it("without a folder: every starter off, each saying why, and Create creates as before", async () => {
    const { host, onClose } = mount();
    typeIn(host, '[data-field="workspace-name"]', "Diet");
    await settled(host);
    expect([...host.querySelectorAll<HTMLElement>("[data-starter]")].map((r) => r.dataset.starter)).toEqual(STARTER_IDS);
    for (const id of STARTER_IDS) {
      expect(row(host, id).dataset.state).toBe("needsFolder");
      expect(box(host, id).checked).toBe(false);
      expect(box(host, id).disabled).toBe(true);
      const why = need(host, `#${box(host, id).getAttribute("aria-describedby") ?? "none"}`);
      expect(why.textContent).toBe("Needs a folder: choose one above.");
    }
    expect(need(host, '[data-part="starters"] legend').textContent).toBe("Start with");
    expect(need(host, '[data-action="create-workspace"]').textContent).toBe("Create");
    press(host, "create-workspace");
    await vi.waitFor(() => { expect(h.navigate).toHaveBeenCalledWith(workspaceHref("diet")); });
    expect(h.createWorkspace).toHaveBeenCalledWith("Diet", null);
    expect(h.planAdd).not.toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("with a folder: all ticked, Continue; an untick stays when the folder is cleared and typed again", async () => {
    const { host } = mount();
    typeIn(host, 'input[name="folder"]', "C:\\pizza");
    await settled(host);
    expect(STARTER_IDS.map((id) => box(host, id).checked)).toEqual([true, true, true, true]);
    expect(row(host, "dashboard").textContent).toContain("Dashboard");
    expect(need(host, '[data-action="create-workspace"]').textContent).toBe("Continue");
    box(host, "git").click();
    typeIn(host, 'input[name="folder"]', "");
    expect(box(host, "files").checked).toBe(false);
    typeIn(host, 'input[name="folder"]', "C:\\other");
    expect(STARTER_IDS.map((id) => box(host, id).checked)).toEqual([true, true, false, true]);
    // None ticked: Create again.
    box(host, "dashboard").click();
    box(host, "files").click();
    box(host, "terminal").click();
    expect(need(host, '[data-action="create-workspace"]').textContent).toBe("Create");
  });

  it("a starter not installed here says so and is left out; the rest goes on", async () => {
    h.readPluginDetails.mockImplementation((id) => (id === "git" ? Promise.reject(new RpcFailure({ code: codes.notFound, message: "no" })) : Promise.resolve(details(id))));
    const { host } = await onStep2();
    expect(row(host, "git").dataset.state).toBe("missing");
    expect(row(host, "git").textContent).toContain("Not installed in this Papote.");
    expect(need(host, '[data-part="starter-asks"]').dataset.plan).toBe("dashboard files terminal");
  });

  it("the Dashboard unticked is neither shown in step 2 nor added", async () => {
    const m = mount();
    typeIn(m.host, '[data-field="workspace-name"]', "Diet");
    typeIn(m.host, 'input[name="folder"]', "C:\\pizza");
    await settled(m.host);
    box(m.host, "dashboard").click();
    press(m.host, "create-workspace");
    await vi.waitFor(() => { expect(step(m.host)).toBe("asks"); });
    expect(need(m.host, '[data-part="starter-asks"]').dataset.plan).toBe("files git terminal");
    expect(m.host.querySelector('[data-grants="dashboard"]')).toBeNull();
    press(m.host, "create-and-add");
    await vi.waitFor(() => { expect(h.navigate).toHaveBeenCalledWith(workspaceHref("diet")); });
    expect(h.planAdd.mock.calls.map((c) => c[1])).toEqual(["files", "git", "terminal"]);
  });

  it("pressed while the starters are read, it waits for them rather than skip what they ask", async () => {
    let answer: (d: PluginDetails) => void = () => undefined;
    h.readPluginDetails.mockImplementation((id) => (id === "files" ? new Promise((resolve) => { answer = resolve; }) : Promise.resolve(details(id))));
    const { host } = mount();
    typeIn(host, '[data-field="workspace-name"]', "Diet");
    typeIn(host, 'input[name="folder"]', "C:\\pizza");
    press(host, "create-workspace");
    await vi.waitFor(() => { expect(need(host, '[data-action="create-workspace"]').textContent).toBe("Checking…"); });
    expect(h.createWorkspace).not.toHaveBeenCalled();
    answer(details("files"));
    await vi.waitFor(() => { expect(step(host)).toBe("asks"); });
    expect(h.createWorkspace).not.toHaveBeenCalled();
  });

  it("closes on Cancel while it waits for them, and that press creates nothing once they answer", async () => {
    const late: (() => void)[] = [];
    h.readPluginDetails.mockImplementation((id) => new Promise((resolve) => { late.push(() => { resolve(details(id)); }); }));
    const { host, onClose } = mount();
    typeIn(host, '[data-field="workspace-name"]', "Diet");
    press(host, "create-workspace");
    await vi.waitFor(() => { expect(need(host, '[data-action="create-workspace"]').textContent).toBe("Checking…"); });
    press(host, "cancel-new-workspace");
    expect(onClose).toHaveBeenCalledTimes(1);
    for (const answer of late) answer();
    // The answers and the steps chained on them run first.
    for (let i = 0; i < 10; i += 1) await Promise.resolve();
    expect(h.createWorkspace).not.toHaveBeenCalled();
    expect(step(host)).toBe("form");
  });
});

describe("step 2: what they ask for", () => {
  it("is shown before anything is sent, optional items unticked; Create and add sends what is left unticked", async () => {
    const { host, onClose } = await onStep2();
    expect(h.createWorkspace).not.toHaveBeenCalled();
    expect(h.planAdd).not.toHaveBeenCalled();
    expect(h.addPlugin).not.toHaveBeenCalled();
    expect(document.activeElement?.textContent).toBe("What these plugins ask for");
    expect(need(host, '[data-grants="files"] [data-request="program:rg"]').dataset.ticked).toBe("false");
    // The Dashboard's asks, its two capabilities in words, ticked as any required item.
    const dash = need(host, '[data-grants="dashboard"]');
    expect(dash.textContent).toContain("Runs agents on their own, on a schedule, paid from your providers");
    expect(dash.textContent).toContain("Sees this workspace's conversations, never what is said in them");
    expect(need(dash, '[data-request="capability:automation"]').dataset.ticked).toBe("true");
    input(host, '[data-grants="dashboard"] [data-request="capability:automation"] input').click();
    input(host, '[data-grants="git"] [data-request="program:git"] input').click();
    press(host, "create-and-add");
    await vi.waitFor(() => { expect(h.navigate).toHaveBeenCalledWith(workspaceHref("diet")); });
    expect(h.createWorkspace).toHaveBeenCalledTimes(1);
    expect(h.createWorkspace).toHaveBeenCalledWith("Diet", "C:\\pizza");
    expect(h.planAdd.mock.calls.map((c) => c[1])).toEqual(STARTER_IDS);
    const sent = Object.fromEntries(h.addPlugin.mock.calls.map(([, id, plan]) => [id, plan.plugins[0]?.declined ?? []]));
    expect(sent).toEqual({ dashboard: ["capability:automation"], files: ["program:rg"], git: ["program:git"], terminal: [] });
    expect(onClose).toHaveBeenCalled();
  });

  it("Back keeps what was typed and ticked", async () => {
    const { host } = await onStep2();
    input(host, '[data-grants="git"] [data-request="program:git"] input').click();
    press(host, "starters-back");
    expect(step(host)).toBe("form");
    expect(input(host, '[data-field="workspace-name"]').value).toBe("Diet");
    expect(document.activeElement).toBe(need(host, '[data-field="workspace-name"]'));
    press(host, "create-workspace");
    await vi.waitFor(() => { expect(step(host)).toBe("asks"); });
    expect(need(host, '[data-grants="git"] [data-request="program:git"]').dataset.ticked).toBe("false");
  });

  it("a folder refused there goes back to step 1, said under the folder, which is focused; nothing is added", async () => {
    h.createWorkspace.mockRejectedValue(new RpcFailure({ code: codes.invalidParams, message: "There is no folder at this path.", data: { field: "folder" } }));
    const { host } = await onStep2();
    press(host, "create-and-add");
    await vi.waitFor(() => { expect(step(host)).toBe("form"); });
    const path = input(host, 'input[name="folder"]');
    expect(document.activeElement).toBe(path);
    expect(path.getAttribute("aria-invalid")).toBe("true");
    expect(host.querySelector('[role="alert"]')?.textContent).toBe("There is no folder at this path.");
    expect(h.planAdd).not.toHaveBeenCalled();
  });
});

describe("step 3: what was not added", () => {
  it("a plan that differs is not added but shown again; Retry adds it and creates nothing", async () => {
    const newer = planOf(planned(details("files"), { version: "2.0.0" }));
    h.planAdd.mockImplementation((_ws, id) => Promise.resolve(id === "files" ? newer : planOf(planned(details(id)))));
    const { host } = await onStep2();
    press(host, "create-and-add");
    await vi.waitFor(() => { expect(step(host)).toBe("result"); });
    expect(h.addPlugin.mock.calls.map((c) => c[1])).toEqual(["dashboard", "git", "terminal"]);
    expect(need(host, '[data-failed="files"]').dataset.outcome).toBe("changed");
    expect(need(host, '[data-part="starter-result"] [data-grants="files"]').textContent).toContain("2.0.0");
    expect(document.activeElement?.textContent).toBe("Diet was created.");
    press(host, "retry-starters");
    await vi.waitFor(() => { expect(h.navigate).toHaveBeenCalledWith(workspaceHref("diet")); });
    expect(h.addPlugin.mock.calls.map((c) => c[1])).toEqual(["dashboard", "git", "terminal", "files"]);
    expect(h.createWorkspace).toHaveBeenCalledTimes(1);
  });

  it("one that fails leaves the others added; Retry tries it alone, and closing opens the workspace", async () => {
    h.addPlugin.mockImplementation((_ws, id) => (id === "git" ? Promise.reject(new RpcFailure({ code: codes.busy, message: "busy" })) : Promise.resolve([id])));
    const { host, onClose } = await onStep2();
    press(host, "create-and-add");
    await vi.waitFor(() => { expect(step(host)).toBe("result"); });
    expect(need(host, '[data-failed="git"]').dataset.outcome).toBe("failed");
    expect(host.querySelector('[data-failed="files"]')).toBeNull();
    expect(host.querySelector('[data-action="investigate"]')).not.toBeNull();
    h.planAdd.mockClear();
    press(host, "retry-starters");
    await vi.waitFor(() => { expect(h.planAdd).toHaveBeenCalledTimes(1); });
    await vi.waitFor(() => { expect(need(host, '[data-action="retry-starters"]').hasAttribute("disabled")).toBe(false); });
    expect(h.planAdd.mock.calls[0]?.[1]).toBe("git");
    expect(h.createWorkspace).toHaveBeenCalledTimes(1);
    expect(h.navigate).not.toHaveBeenCalled();
    press(host, "close-dialog");
    expect(h.navigate).toHaveBeenCalledWith(workspaceHref("diet"));
    expect(onClose).toHaveBeenCalled();
  });
});

describe("while it creates and adds", () => {
  it("every box is disabled, and ticks sent then change nothing that is granted", async () => {
    let created: () => void = () => undefined;
    h.createWorkspace.mockImplementation((name, folder) => new Promise((resolve) => { created = () => { resolve({ slug: "diet", name, folder }); }; }));
    const { host } = await onStep2();
    press(host, "create-and-add");
    const rg = () => input(host, '[data-grants="files"] [data-request="program:rg"] input');
    await vi.waitFor(() => { expect(rg().disabled).toBe(true); });
    expect(input(host, '[data-grants="git"] [data-request="program:git"] input').disabled).toBe(true);
    expect(box(host, "git").disabled).toBe(true);
    created();
    await vi.waitFor(() => { expect(h.navigate).toHaveBeenCalledWith(workspaceHref("diet")); });
  });

  it("the flow ignores a tick of a starter or an item until it is idle again", async () => {
    let created: (ws: Workspace) => void = () => undefined;
    const addPlugin = vi.fn((_ws: string, id: string) => Promise.resolve([id]));
    const deps = {
      readDetails: (id: string) => Promise.resolve(details(id)),
      create: () => new Promise<Workspace>((resolve) => { created = resolve; }),
      explain: String,
      planAdd: (_ws: string, id: string) => Promise.resolve(planOf(planned(details(id)))),
      addPlugin,
    };
    const finish = vi.fn();
    const flow = createRoot((d) => { dispose = d; return createNewWorkspaceFlow(deps, { focusField: () => undefined, focusStep: () => undefined, finish }); });
    flow.open();
    flow.setName("Diet");
    flow.setFolder("C:\\pizza");
    await flow.submitForm();
    expect(flow.step()).toBe("asks");
    const done = flow.createAndAdd();
    expect(flow.sending()).toBe(true);
    flow.toggleItem("git", "program:git", false);
    flow.tick("terminal", false);
    expect(flow.declined().git).toEqual([]);
    expect(flow.rows().find((r) => r.id === "terminal")?.ticked).toBe(true);
    created({ slug: "diet", name: "Diet", folder: "C:\\pizza" } as Workspace);
    await done;
    expect(finish).toHaveBeenCalledWith("diet");
    expect(addPlugin.mock.calls.map((c) => c[1])).toEqual(STARTER_IDS);
    const git = addPlugin.mock.calls.find((c) => c[1] === "git") as unknown as [string, string, AddPlan];
    expect(git[2].plugins[0]?.declined ?? []).toEqual([]);
    expect(flow.sending()).toBe(false);
    flow.tick("terminal", false);
    expect(flow.rows().find((r) => r.id === "terminal")?.ticked).toBe(false);
  });
});

describe("step 3: a lost answer, and names", () => {
  it("a failure names its plugin; Retry of one the core already added is done, not refused again", async () => {
    let tries = 0;
    h.addPlugin.mockImplementation((_ws, id) => (id === "git" && tries++ === 0 ? Promise.reject(new RpcFailure({ code: codes.disconnected, message: "closed" })) : Promise.resolve([id])));
    const { host } = await onStep2();
    press(host, "create-and-add");
    await vi.waitFor(() => { expect(step(host)).toBe("result"); });
    expect(need(host, '[data-failed="git"]').textContent).toMatch(/^Git: /);
    // The core had saved it: its plan is now refused as already added.
    h.planAdd.mockImplementation((_ws, id) => Promise.reject(new RpcFailure({ code: codes.conflict, message: "Git is already added.", data: { reason: "already-added", plugin: { id }, plugins: [id] } })));
    press(host, "retry-starters");
    await vi.waitFor(() => { expect(h.navigate).toHaveBeenCalledWith(workspaceHref("diet")); });
    // One add per starter: Retry sent none again.
    expect(h.addPlugin).toHaveBeenCalledTimes(STARTER_IDS.length);
  });

  it("step 2 shows the tool folders a program is given, beside its requests", async () => {
    const homed = (id: string) => {
      const d = details(id);
      return id === "files" ? details(id, { permissions: { ...d.permissions, programs: { ...d.permissions.programs, homes: { rg: ["CARGO_HOME"] } } } }) : d;
    };
    h.readPluginDetails.mockImplementation((id) => Promise.resolve(homed(id)));
    const { host } = await onStep2();
    expect(need(host, '[data-grants="files"] [data-homes="rg"] [data-home="CARGO_HOME"]').textContent).toContain("CARGO_HOME");
    expect(host.querySelector('[data-grants="git"] [data-homes]')).toBeNull();
  });
});

describe("each opening", () => {
  it("starts clean, and a slow answer from an earlier opening changes nothing", async () => {
    const late: ((d: PluginDetails) => void)[] = [];
    h.readPluginDetails.mockImplementation(() => new Promise((resolve) => { late.push(resolve); }));
    const { host, setOpen } = mount();
    typeIn(host, '[data-field="workspace-name"]', "Diet");
    typeIn(host, 'input[name="folder"]', "C:\\pizza");
    setOpen(false);
    h.readPluginDetails.mockImplementation(() => Promise.reject(new RpcFailure({ code: codes.notFound, message: "no" })));
    setOpen(true);
    await settled(host);
    for (const answer of late) answer(details("files"));
    // The earlier opening's answers and the steps chained on them run first.
    for (let i = 0; i < 5; i += 1) await Promise.resolve();
    expect(STARTER_IDS.map((id) => row(host, id).dataset.state)).toEqual(["missing", "missing", "missing", "missing"]);
    expect(input(host, '[data-field="workspace-name"]').value).toBe("");
    expect(input(host, 'input[name="folder"]').value).toBe("");
  });
});
