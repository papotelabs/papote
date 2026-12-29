// @vitest-environment jsdom
// Which instruction files a reply's model call was given (state/promptSources.ts) and the button
// that shows them (ui/dock/PromptSourcesButton.tsx): what changed from the call before (a file
// added, removed or with another fingerprint, or the generated parts alone), never on the first
// call nor on a message without the field, each lane compared apart; the popover lists the files,
// marks the changes, gives the whole fingerprint in a tooltip and to copy, and closes on Escape.

import type { Message } from "@bindings/Message";
import type { PromptSource } from "@bindings/PromptSource";
import type { PromptSources } from "@bindings/PromptSources";
import type { Turn } from "@bindings/Turn";
import { createComponent, createRoot, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { createPromptViews, diffSources, promptViews, shortFingerprint, sourceKey, type PromptEntry, type PromptView } from "../src/state/promptSources";
import { kindText, originText } from "../src/state/promptStrings";
import { PromptSourcesButton } from "../src/ui/dock/PromptSourcesButton";

const fp = (c: string) => c.repeat(40);
const RULES: PromptSource = { kind: "rules", origin: { kind: "papote" }, path: "crates/papote-core/src/rules.md", fingerprint: fp("a") };
const PERMS: PromptSource = { kind: "permissions", origin: { kind: "papote" }, path: "crates/papote-core/src/permissions.md", fingerprint: fp("b") };
const WS: PromptSource = { kind: "workspaceInstructions", origin: { kind: "workspace" }, path: ".papote/instructions.md", fingerprint: fp("c") };
const AGENT: PromptSource = { kind: "agent", origin: { kind: "plugin", plugin: "git" }, path: "agents/engineer.md", fingerprint: fp("d") };
const sources = (whole: string, ...files: PromptSource[]): PromptSources => ({ fingerprint: fp(whole), sources: files });
/** Made at the number its id ends with: `m_3` at 3 ms. */
const entry = (id: string, s: PromptSources | undefined, lane = ""): PromptEntry => ({ id, lane, at: Number(id.slice(2)), sources: s });

describe("what changed between two calls", () => {
  it("names a file by its kind, origin and path", () => {
    expect(sourceKey(AGENT)).not.toBe(sourceKey({ ...AGENT, origin: { kind: "plugin", plugin: "wiki" } }));
    expect(sourceKey(RULES)).toBe(sourceKey({ ...RULES, fingerprint: fp("e") }));
  });

  it("lists the removed files, then the added and the changed ones", () => {
    const after = [RULES, { ...WS, fingerprint: fp("e") }, AGENT];
    expect(diffSources([RULES, PERMS, WS], after)).toEqual([
      { change: "removed", source: PERMS },
      { change: "changed", source: after[1], before: fp("c") },
      { change: "added", source: AGENT },
    ]);
    expect(diffSources([RULES], [RULES])).toEqual([]);
  });

  it("marks no change on the first call nor on the same text, and skips messages without the field", () => {
    const views = promptViews([entry("m_1", undefined), entry("m_2", sources("1", RULES)), entry("m_3", undefined), entry("m_4", sources("1", RULES))]);
    expect([...views.keys()]).toEqual(["m_2", "m_4"]);
    expect(views.get("m_2")?.changes).toBeNull();
    expect(views.get("m_4")?.changes).toBeNull();
  });

  it("compares with the previous call that carries instructions", () => {
    const views = promptViews([entry("m_1", sources("1", RULES)), entry("m_2", undefined), entry("m_3", sources("2", RULES, WS))]);
    expect(views.get("m_3")?.changes).toEqual([{ change: "added", source: WS }]);
  });

  it("says when only the generated parts changed: a new whole text, the same files", () => {
    const views = promptViews([entry("m_1", sources("1", RULES, WS)), entry("m_2", sources("2", RULES, WS))]);
    expect(views.get("m_2")?.changes).toEqual([]);
  });

  it("compares each lane apart: a called agent's runs are not the conversation's", () => {
    const views = promptViews([
      entry("m_1", sources("1", RULES)),
      entry("m_2", sources("9", AGENT), "git.engineer"),
      entry("m_3", sources("1", RULES)),
      entry("m_4", sources("8", AGENT), "git.engineer"),
    ]);
    expect(views.get("m_2")?.changes).toBeNull();
    expect(views.get("m_3")?.changes).toBeNull();
    expect(views.get("m_4")?.changes).toEqual([]);
  });

  it("keeps when each call was made, and the call before of its lane", () => {
    const views = promptViews([
      entry("m_1", sources("1", RULES)),
      entry("m_2", sources("9", AGENT), "git.engineer"),
      entry("m_3", undefined),
      entry("m_4", sources("2", RULES)),
    ]);
    expect([views.get("m_1"), views.get("m_2"), views.get("m_4")].map((v) => [v?.at, v?.beforeAt])).toEqual([[1, null], [2, null], [4, 1]]);
  });

  it("reads the conversation's assistant messages in timeline order, a nested run's on its agent's lane", () => {
    const msg = (id: string, turnId: string, s?: PromptSources, role: Message["role"] = "assistant") =>
      ({ id, conversationId: "c_1", turnId, role, status: "complete", createdAt: 0, blocks: [], promptSources: s }) as Message;
    const [messages, setMessages] = createSignal<Record<string, Message>>({
      m_1: msg("m_1", "r_1", sources("1", RULES)),
      m_2: msg("m_2", "r_2", sources("9", AGENT)),
      m_3: msg("m_3", "r_1", sources("1", RULES), "user"),
      m_4: msg("m_4", "r_1", sources("2", RULES)),
    });
    const turns = { r_2: { parent: { agent: "git.engineer", turn: "r_1" } } } as unknown as Record<string, Turn>;
    createRoot((dispose) => {
      const view = createPromptViews(messages, () => turns, () => ["m:m_1", "k:card", "m:m_2", "m:m_3", "m:m_4", "m:gone"]);
      expect(view("m_1")?.changes).toBeNull();
      expect(view("m_2")?.changes).toBeNull();
      expect(view("m_3")).toBeUndefined();
      expect(view("m_4")?.changes).toEqual([]);
      setMessages((m) => ({ ...m, m_4: msg("m_4", "r_1", sources("1", RULES)) }));
      expect(view("m_4")?.changes).toBeNull();
      dispose();
    });
  });

  it("words each kind and origin, and shortens a fingerprint to 12 digits", () => {
    expect([RULES, PERMS, WS, AGENT].map((s) => kindText(s.kind))).toEqual(["Papote's rules", "Permissions", "Workspace instructions", "Agent file"]);
    expect([RULES, WS, AGENT].map((s) => originText(s.origin))).toEqual(["Papote built-in", "This workspace", "Plugin git"]);
    expect(shortFingerprint(fp("a"))).toBe("aaaaaaaaaaaa");
  });
});

describe("the Instructions button", () => {
  let dispose: (() => void) | undefined;
  let host: HTMLElement;
  afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

  function draw(shown: Pick<PromptView, "sources" | "changes">): HTMLButtonElement {
    const view: PromptView = { ...shown, at: 0, beforeAt: null };
    vi.stubGlobal("ResizeObserver", class { observe() { /* nothing to measure */ } disconnect() { /* nothing held */ } });
    host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(PromptSourcesButton, { message: "m_1", view }), host);
    const button = host.querySelector<HTMLButtonElement>('button[data-action="prompt-sources"]');
    if (!button) throw new Error("no button");
    return button;
  }
  const panel = () => document.querySelector<HTMLElement>("[data-prompt-sources]");

  it("is a quiet button, closed at first, that opens the list of files", () => {
    const button = draw({ sources: sources("1", RULES, AGENT), changes: null });
    expect(button.textContent).toBe("Instructions");
    expect(button.hasAttribute("data-changed")).toBe(false);
    expect(button.getAttribute("aria-controls")).toBe("instructions-m_1");
    expect(panel()).toBeNull();
    button.click();
    const rows = [...(panel()?.querySelectorAll("[data-prompt-source]") ?? [])];
    expect(rows.map((r) => r.getAttribute("data-prompt-source"))).toEqual([RULES.path, AGENT.path]);
    expect(rows[1]?.textContent).toContain("Agent file");
    expect(rows[1]?.textContent).toContain("Plugin git");
    expect(rows[1]?.textContent).toContain("dddddddddddd");
    expect(rows[1]?.querySelector("[data-fingerprint]")?.getAttribute("title")).toContain(`--find-object=${fp("d")}`);
    expect(panel()?.querySelector("[data-prompt-changes]")).toBeNull();
    expect(panel()?.closest('[role="dialog"]')?.getAttribute("aria-label")).toBe("Instructions of this model call");
    // Outside a conversation's scope nothing says where a text sent would open: no button for it.
    expect(panel()?.querySelector('button[data-action^="see-sent"]')).toBeNull();
  });

  it("closes on Escape", () => {
    draw({ sources: sources("1", RULES), changes: null }).click();
    expect(panel()).not.toBeNull();
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(panel()).toBeNull();
  });

  it("copies the whole fingerprint", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    vi.stubGlobal("navigator", { clipboard: { writeText } });
    draw({ sources: sources("1", RULES), changes: null }).click();
    panel()?.querySelector<HTMLButtonElement>('button[aria-label="Copy the fingerprint"]')?.click();
    await vi.waitFor(() => { expect(writeText).toHaveBeenCalledWith(fp("a")); });
  });

  it("says which files changed, with the fingerprint a changed one had", () => {
    const changed = { ...WS, fingerprint: fp("e") };
    const button = draw({
      sources: sources("2", RULES, changed, AGENT),
      changes: [{ change: "removed", source: PERMS }, { change: "changed", source: changed, before: fp("c") }, { change: "added", source: AGENT }],
    });
    expect(button.textContent).toBe("Instructions changed");
    expect(button.hasAttribute("data-changed")).toBe(true);
    button.click();
    const rows = [...(panel()?.querySelectorAll("[data-prompt-changes] [data-change]") ?? [])];
    expect(rows.map((r) => r.getAttribute("data-change"))).toEqual(["removed", "changed", "added"]);
    expect(rows.map((r) => r.textContent.split(" ")[0])).toEqual(["Removed", "Changed", "Added"]);
    expect(rows[2]?.textContent).toContain("Added Agent file agents/engineer.md Plugin git");
    expect(rows[1]?.querySelector("[data-prompt-was]")?.textContent).toBe("was cccccccccccc");
  });

  it("says the generated parts changed when no file did, and when a call was given no file", () => {
    draw({ sources: sources("2"), changes: [] }).click();
    expect(panel()?.querySelector("[data-prompt-generated]")?.textContent).toContain("workspace, plugins, links");
    expect(panel()?.textContent).toContain("No instruction file");
  });
});
