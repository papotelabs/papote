// @vitest-environment jsdom
// The Start dialog's `file` and `conversation` inputs drawn (ui/prepared/StartRefInputs.tsx): a path
// field with Browse… over the workspace folder, a whole path made relative and one outside refused
// beside the field, a plain field saying so without a folder; a picker of the workspace's
// conversations by title that sends the id, chooses on Enter without starting, clears when
// optional, and says loading, none and a failed read with Retry; a value the server refuses said
// legibly with Start off, until the value is corrected.

import type { FsStatResult } from "@bindings/FsStatResult";
import type { PresetInput } from "@bindings/PresetInput";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PreparedRenderResult, PreparedRunParams, PreparedStartResult } from "../src/api/preparedWire";
import { RpcFailure, codes } from "../src/api/rpc";
import type { TopicState } from "../src/api/topics";
import type { StartDialogRequest } from "../src/state/preparedDialog";
import { StartDialog } from "../src/ui/prepared/StartDialog";
import type { RefDeps } from "../src/ui/prepared/StartInputs";
import type { StartDeps } from "../src/ui/prepared/startModel";
import { presetFixture } from "./preparedFixtures";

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
  document.body.innerHTML = "";
});

const rendered = (text: string): PreparedRenderResult => ({ status: "rendered", text, env: [], papote: {}, inputs: [], parts: [{ text }], at: "T1", missingInputs: [] });

const conversation = (id: string, title: string, updatedAt: number) => ({ id, title, updatedAt, createdAt: 0, workspace: "dev" });

function snapshot(folder: string | null, conversations: Record<string, unknown> = {}): WorkspaceSnapshot {
  return { workspace: { slug: "dev", folder }, conversations, agentDefaults: {}, generalAgentDefault: null, prepared: {} } as unknown as WorkspaceSnapshot;
}

interface Mounted {
  renders: PreparedRunParams[];
  start: ReturnType<typeof vi.fn<(p: PreparedRunParams) => Promise<PreparedStartResult>>>;
  setTopic: (state: TopicState<WorkspaceSnapshot>) => void;
  retry: ReturnType<typeof vi.fn<(slug: string) => void>>;
  slugs: (string | null)[];
}

const ready = (data: WorkspaceSnapshot): TopicState<WorkspaceSnapshot> => ({ status: "ready", error: null, errorCode: null, data });

function mount(
  inputs: PresetInput[],
  topic: TopicState<WorkspaceSnapshot>,
  answer: (p: PreparedRunParams) => Promise<PreparedRenderResult> = () => Promise.resolve(rendered("ok")),
  over: Partial<StartDialogRequest> = {},
): Mounted {
  const renders: PreparedRunParams[] = [];
  const start = vi.fn<(p: PreparedRunParams) => Promise<PreparedStartResult>>().mockResolvedValue({ status: "started", conversation: "c_new" });
  const deps: StartDeps = { render: (p) => { renders.push(p); return answer(p); }, start, opened: vi.fn(), lost: vi.fn() };
  const [state, setState] = createSignal(topic);
  const retry = vi.fn<(slug: string) => void>();
  const slugs: (string | null)[] = [];
  const stat = (path: string): Promise<FsStatResult> => Promise.resolve({ path, kind: "file", access: "write" });
  const refs: RefDeps = {
    workspace: (slug) => () => { slugs.push(slug()); return state(); },
    retry,
    browser: () => ({ scoped: false, list: () => Promise.reject(new Error("not listed")), stat }),
  };
  const request: StartDialogRequest = { workspace: "dev", place: "new-menu", facts: {}, preset: presetFixture("own.1", { title: "Refs", places: ["new-menu"], inputs }), ...over };
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(StartDialog, { open: { key: 1, request }, deps, refs }), host);
  return { renders, start, setTopic: (s) => { setState(() => s); }, retry, slugs };
}

const q = (sel: string) => document.querySelector<HTMLElement>(sel);
const field = (name: string) => document.querySelector<HTMLInputElement>(`input[data-input="${name}"]`);
const startButton = () => document.querySelector<HTMLButtonElement>('[data-action="start-prepared"]');
const startOn = () => startButton()?.disabled === false;
function type(el: HTMLInputElement | null, value: string): void {
  if (!el) throw new Error("no field");
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const key = (el: HTMLElement | null, k: string, over: KeyboardEventInit = {}) => {
  el?.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true, ...over }));
};

describe("a file input", () => {
  const doc: PresetInput = { name: "doc", label: "Spec", type: "file", required: true };

  it("is a path field with Browse…, and a whole path inside the folder goes as relative", async () => {
    const m = mount([doc], ready(snapshot("C:\\ws")));
    expect(q('[data-part="start-inputs"]')?.textContent).toContain("Spec (required)");
    expect(field("doc")?.getAttribute("aria-required")).toBe("true");
    expect(q('[data-ref-input="file"] [data-action="browse"]')?.getAttribute("aria-label")).toContain("Spec");
    expect(q('[data-ref-input="file"]')?.textContent).toContain("never the file's contents");
    type(field("doc"), "C:\\ws\\docs\\a.md");
    await vi.waitFor(() => { expect(m.renders.at(-1)?.inputs).toEqual({ doc: "docs/a.md" }); });
    // The field keeps what was typed until it is left; then it shows the relative path.
    expect(field("doc")?.value).toBe("C:\\ws\\docs\\a.md");
    field("doc")?.dispatchEvent(new FocusEvent("blur"));
    await vi.waitFor(() => { expect(field("doc")?.value).toBe("docs/a.md"); });
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
  });

  it("refuses a file outside the folder beside the field", async () => {
    mount([doc], ready(snapshot("C:\\ws")));
    type(field("doc"), "D:\\elsewhere\\x.md");
    field("doc")?.dispatchEvent(new FocusEvent("blur"));
    await vi.waitFor(() => { expect(q('[data-ref-input="file"] [data-part="path-error"]')?.textContent).toBe("This file is outside the workspace folder: pick one inside it."); });
    expect(field("doc")?.getAttribute("aria-invalid")).toBe("true");
  });

  it("says plainly when the workspace has no folder, and still takes a typed path", async () => {
    const m = mount([doc], ready(snapshot(null)));
    expect(q('[data-part="file-no-folder"]')?.textContent).toContain("This workspace has no folder");
    expect(q('[data-ref-input="file"] [data-action="browse"]')).toBeNull();
    type(field("doc"), "docs/b.md");
    await vi.waitFor(() => { expect(m.renders.at(-1)?.inputs).toEqual({ doc: "docs/b.md" }); });
    type(field("doc"), "/etc/passwd");
    field("doc")?.dispatchEvent(new Event("change", { bubbles: true }));
    await vi.waitFor(() => { expect(q('[data-ref-input="file"] [data-part="path-error"]')?.textContent).toContain("absolute path"); });
  });

  it("says the folder is being read, then shows Browse… once it is", async () => {
    const m = mount([doc], { status: "loading", error: null, errorCode: null, data: undefined });
    expect(q('[data-part="ref-loading"]')?.textContent).toBe("Reading the workspace folder…");
    expect(m.slugs).toContain("dev");
    m.setTopic(ready(snapshot("C:\\ws")));
    await vi.waitFor(() => { expect(q('[data-ref-input="file"] [data-action="browse"]')).not.toBeNull(); });
  });

  it("shows a value the server refused legibly, keeps Start off, and recovers once corrected", async () => {
    const refusal = new RpcFailure({ code: codes.invalidParams, message: "input \"doc\": \"/x\" is an absolute path: give a path relative to the workspace folder" });
    mount([doc], ready(snapshot(null)), (p) => (p.inputs?.doc === "/x" ? Promise.reject(refusal) : Promise.resolve(rendered("ok"))));
    type(field("doc"), "/x");
    await vi.waitFor(() => { expect(q('[data-part="start-error"]')?.textContent).toBe(refusal.message); });
    expect(q('[data-action="retry-render"]')).toBeNull();
    expect(q('[data-ref-input="file"] [data-part="path-error"]')?.textContent).toContain("is an absolute path");
    expect(startOn()).toBe(false);
    type(field("doc"), "x.md");
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
    expect(q('[data-part="start-error"]')).toBeNull();
  });
});

describe("a conversation input", () => {
  const ref: PresetInput = { name: "ref", label: "Earlier", type: "conversation" };
  const three = {
    c_a: conversation("c_a", "Fix the dock", 1),
    c_b: conversation("c_b", "Review PAP-482", 3),
    c_c: conversation("c_c", "Plan the release", 2),
    c_d: null,
  };
  const listed = () => [...document.querySelectorAll<HTMLElement>("[data-suggestion]")].map((o) => o.dataset.suggestion);

  it("lists the conversations by title, most recent first, and Enter chooses one without starting", async () => {
    const m = mount([ref], ready(snapshot("C:\\ws", three)));
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
    const input = field("ref");
    input?.focus();
    await vi.waitFor(() => { expect(listed()).toEqual(["c_b", "c_c", "c_a"]); });
    expect(document.querySelector("[data-suggestion='c_b']")?.textContent).toContain("Review PAP-482");
    type(input, "plan");
    await vi.waitFor(() => { expect(listed()).toEqual(["c_c"]); });
    key(input, "ArrowDown");
    key(input, "Enter");
    await vi.waitFor(() => { expect(input?.dataset.chosen).toBe("c_c"); });
    expect(input?.value).toBe("Plan the release");
    await vi.waitFor(() => { expect(m.renders.at(-1)?.inputs).toEqual({ ref: "c_c" }); });
    key(input, "Enter");
    expect(m.start).not.toHaveBeenCalled();
  });

  it("drops the choice when the person types again, and clears when optional", async () => {
    const m = mount([ref], ready(snapshot("C:\\ws", three)));
    const input = field("ref");
    input?.focus();
    await vi.waitFor(() => { expect(listed()).toHaveLength(3); });
    document.querySelector<HTMLElement>("[data-suggestion='c_a']")?.click();
    await vi.waitFor(() => { expect(input?.dataset.chosen).toBe("c_a"); });
    q('[data-action="clear-conversation"]')?.click();
    await vi.waitFor(() => { expect(input?.dataset.chosen).toBe(""); });
    expect(input?.value).toBe("");
    type(input, "zzz");
    await vi.waitFor(() => { expect(q('[data-part="conversation-no-match"]')?.textContent).toContain("zzz"); });
    await vi.waitFor(() => { expect(m.renders.at(-1)?.inputs).toEqual({ ref: "" }); });
  });

  it("a required one has no Clear, and Start waits for a choice", async () => {
    mount([{ ...ref, required: true }], ready(snapshot("C:\\ws", three)));
    expect(field("ref")?.getAttribute("aria-required")).toBe("true");
    expect(q('[data-part="start-inputs"]')?.textContent).toContain("Earlier (required)");
    await vi.waitFor(() => { expect(q('[data-part="start-off"]')?.textContent).toContain("Earlier"); });
    expect(startOn()).toBe(false);
    expect(q('[data-action="clear-conversation"]')).toBeNull();
  });

  it("says loading, none, and a failed read with Retry, each apart", async () => {
    const m = mount([ref], { status: "loading", error: null, errorCode: null, data: undefined });
    expect(q('[data-part="ref-loading"]')?.textContent).toContain("Loading this workspace's conversations");
    expect(field("ref")?.disabled).toBe(true);
    m.setTopic({ status: "error", error: "Subscription refused.", errorCode: codes.internal, data: undefined });
    await vi.waitFor(() => { expect(q('[data-part="ref-failed"]')?.textContent).toContain("Subscription refused."); });
    q('[data-action="retry-workspace"]')?.click();
    expect(m.retry).toHaveBeenCalledWith("dev");
    m.setTopic(ready(snapshot("C:\\ws", { c_x: null })));
    await vi.waitFor(() => { expect(q('[data-part="conversation-none"]')?.textContent).toBe("This workspace has no conversation yet."); });
    expect(field("ref")?.disabled).toBe(true);
  });

  it("shows a refused conversation legibly with Start off, and recovers once another is chosen", async () => {
    const refusal = new RpcFailure({ code: codes.invalidParams, message: "input \"ref\": no conversation c_b in this workspace" });
    mount([ref], ready(snapshot("C:\\ws", three)), (p) => (p.inputs?.ref === "c_b" ? Promise.reject(refusal) : Promise.resolve(rendered("ok"))));
    const input = field("ref");
    input?.focus();
    await vi.waitFor(() => { expect(listed()).toHaveLength(3); });
    document.querySelector<HTMLElement>("[data-suggestion='c_b']")?.click();
    await vi.waitFor(() => { expect(q('[data-part="start-error"]')?.textContent).toBe(refusal.message); });
    expect(q('[data-ref-input="conversation"] [data-error="true"]')?.textContent).toBe("no conversation c_b in this workspace");
    expect(startOn()).toBe(false);
    input?.focus();
    type(input, "dock");
    await vi.waitFor(() => { expect(listed()).toEqual(["c_a"]); });
    document.querySelector<HTMLElement>("[data-suggestion='c_a']")?.click();
    await vi.waitFor(() => { expect(startOn()).toBe(true); });
    expect(q('[data-part="start-error"]')).toBeNull();
  });

  it("works in Test start: the draft's inputs drawn, the choice rendered, nothing to start", async () => {
    const draft = { title: "Draft", inputs: [ref, { name: "doc", type: "file" as const, default: "a.md" }] };
    const m = mount([], ready(snapshot("C:\\ws", three)), undefined, { draft });
    expect(field("doc")?.value).toBe("a.md");
    const input = field("ref");
    input?.focus();
    await vi.waitFor(() => { expect(listed()).toHaveLength(3); });
    document.querySelector<HTMLElement>("[data-suggestion='c_b']")?.click();
    await vi.waitFor(() => { expect(m.renders.at(-1)).toMatchObject({ draft, inputs: { ref: "c_b", doc: "a.md" } }); });
    expect(startButton()).toBeNull();
  });

  it("subscribes to nothing when no input names the workspace", () => {
    const m = mount([{ name: "t", type: "text" }], ready(snapshot(null)));
    expect(m.slugs.every((s) => s === null)).toBe(true);
  });
});
