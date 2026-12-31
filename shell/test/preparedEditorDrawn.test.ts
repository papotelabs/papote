// @vitest-environment jsdom
// Settings › Prepared conversations › the editor, drawn: Save and Test start stay off until the
// core checked the current template valid; Save with faults shows each error under its field and
// focuses the first; a template error says its line and offers Go to line and the closing tag; a
// check that could not run says so and retries; the prompt's label says what a start does; a
// secret-looking env name asks before saving; Test start opens the Start dialog with the draft;
// Escape, Cancel and the crumb ask before discarding changes; no approval level is drawn.

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { PreparedCheckResult } from "../src/api/preparedWire";
import { startDialog } from "../src/state/preparedDialog";
import { subPlace } from "../src/ui/settings/SettingsCrumbs";
import { presetFixture, usesFixture } from "./preparedFixtures";
import {
  action, answer, describedText, dialog, escape, field, mountEditor, saveOn, stubPage, text, type, unmount, validCheck,
} from "./preparedEditorMount";

beforeAll(stubPage);
afterEach(unmount);

const fill = (title: string, prompt: string) => { type(text("title"), title); type(text("prompt"), prompt); };

describe("Save and the checks", () => {
  it("keeps Save and Test start off until the current template is checked valid", async () => {
    let answerNow: ((r: PreparedCheckResult) => void) | undefined;
    const { check } = mountEditor({ check: () => new Promise((r) => { answerNow = r; }) });
    expect(saveOn()).toBe(false);
    // An empty template is the shell's own fault: the core is not asked.
    type(text("prompt"), "Plan {{ papote.workspace }}");
    await vi.waitFor(() => { expect(check).toHaveBeenCalledTimes(1); });
    expect(check.mock.calls[0]?.[0]).toMatchObject({ workspace: "dev", draft: { prompt: "Plan {{ papote.workspace }}", syntax: "jinja", places: ["start"] } });
    expect(saveOn()).toBe(false);
    expect(action("preset-test")?.disabled).toBe(true);
    answerNow?.(validCheck());
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    expect(action("preset-test")?.disabled).toBe(false);
  });

  it("says the name shows in menus and on the conversation's row, not as its title", () => {
    mountEditor();
    const name = document.querySelector<HTMLInputElement>('input[data-field="title"]');
    expect(name?.labels?.[0]?.textContent).toContain("in menus and on the conversation's row");
    expect(document.body.textContent).not.toContain("the conversation's title");
  });

  it("shows each fault under its field, tied to it, and focuses the first on Save", async () => {
    const { onSave } = mountEditor();
    type(text("prompt"), "Plan");
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    action("preset-save")?.click();
    const name = text("title");
    await vi.waitFor(() => { expect(document.activeElement).toBe(name); });
    expect(name?.getAttribute("aria-invalid")).toBe("true");
    expect(describedText(name)).toBe("Give it a name.");
    expect(onSave).not.toHaveBeenCalled();
  });

  it("saves the form once checked, its places and inputs with it", async () => {
    const { onSave } = mountEditor();
    fill("Plan", "Plan {{ fact.workspace }}");
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    action("preset-save")?.click();
    expect(onSave).toHaveBeenCalledWith(expect.objectContaining({ title: "Plan", prompt: "Plan {{ fact.workspace }}", places: ["start"], inputs: [] }));
  });
});

describe("the template's check, drawn", () => {
  it("says a template error's line, goes to it, and offers the closing tag the core found right", async () => {
    const failed: PreparedCheckResult = { status: "failed", line: 2, message: "unexpected end of input, expected endif" };
    mountEditor({ check: (p) => Promise.resolve(p.draft.prompt?.endsWith("{% endif %}") === true ? validCheck() : failed) });
    fill("T", "Hi\n{% if x %}urgent\nbye");
    const box = () => document.querySelector('[data-part="template-error"]');
    await vi.waitFor(() => { expect(box()?.textContent).toContain("Template error, line 2"); });
    expect(box()?.textContent).toContain("unexpected end of input");
    // The live region holds the error, its heading included, so it is announced.
    const live = document.querySelector('[role="status"][data-part="check"]');
    expect(live?.contains(box() ?? null)).toBe(true);
    expect(live?.textContent).toContain("Template error, line 2");
    expect(describedText(text("prompt"))).toContain("Template error, line 2");
    expect(saveOn()).toBe(false);
    action("check-goto")?.click();
    const area = text("prompt");
    expect(document.activeElement).toBe(area);
    expect(area?.value.slice(area.selectionStart ?? 0, area.selectionEnd ?? 0)).toBe("{% if x %}urgent");
    await vi.waitFor(() => { expect(action("check-fix")?.textContent).toBe("Insert {% endif %} at the end"); });
    action("check-fix")?.click();
    expect(text("prompt")?.value).toBe("Hi\n{% if x %}urgent\nbye{% endif %}");
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    expect(box()).toBeNull();
  });

  it("says a check that could not run is not a template error, and checks again", async () => {
    let down = true;
    const { check } = mountEditor({ check: () => (down ? Promise.reject(new Error("not connected")) : Promise.resolve(validCheck())) });
    fill("T", "Hi");
    const note = () => document.querySelector('[data-part="check-unreachable"]');
    await vi.waitFor(() => { expect(note()?.textContent).toContain("not connected"); });
    expect(note()?.textContent).toContain("not an error in the template");
    expect(document.querySelector('[role="status"][data-part="check"]')?.contains(note())).toBe(true);
    expect(document.querySelector('[data-part="template-error"]')).toBeNull();
    expect(saveOn()).toBe(false);
    down = false;
    action("check-retry")?.click();
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    expect(check.mock.calls.length).toBeGreaterThanOrEqual(2);
  });

  it("labels the prompt with what a start does with the current form", async () => {
    let dialogNeeded = false;
    mountEditor({ check: () => Promise.resolve(validCheck({ needsDialog: dialogNeeded })) });
    const label = () => document.querySelector('[data-part="prompt-label"]')?.textContent ?? "";
    expect(label()).toBe("Prompt(template, Jinja syntax)");
    type(text("prompt"), "Hi");
    await vi.waitFor(() => { expect(label()).toContain("opens in the composer, unsent"); });
    dialogNeeded = true;
    type(text("prompt"), "Hi {{ env.USER }}");
    await vi.waitFor(() => { expect(label()).toContain("sent when Start is pressed"); });
    dialogNeeded = false;
    type(text("prompt"), "Hi");
    action("input-add")?.click();
    // An input always opens the dialog, before the core answers.
    expect(label()).toContain("sent when Start is pressed");
  });
});

describe("env variables", () => {
  const usesEnv = (env: string[]) => () => Promise.resolve(validCheck({ uses: usesFixture({ env }), needsDialog: true }));

  it("lists the env variables used, and asks before saving one named like a secret", async () => {
    const { onSave } = mountEditor({ check: usesEnv(["GH_TOKEN", "GITHUB_USER"]) });
    fill("T", "{{ env.GH_TOKEN }} {{ env.GITHUB_USER }}");
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    expect(document.querySelector('[data-part="env-warning"]')?.textContent).toContain("Uses 2 environment variables: GH_TOKEN and GITHUB_USER");
    action("preset-save")?.click();
    expect(dialog("preset-secret")?.hasAttribute("open")).toBe(true);
    expect(dialog("preset-secret")?.textContent).toContain("GH_TOKEN");
    expect(dialog("preset-secret")?.textContent).not.toContain("GITHUB_USER");
    answer("preset-secret", "Keep editing")?.click();
    expect(onSave).not.toHaveBeenCalled();
    action("preset-save")?.click();
    answer("preset-secret", "Save")?.click();
    expect(onSave).toHaveBeenCalledTimes(1);
  });

  it("does not ask again for the secret names the saved preset already had", async () => {
    const own = presetFixture("own.1", { places: ["start"], prompt: "{{ env.GH_TOKEN }}", uses: usesFixture({ env: ["GH_TOKEN"] }) });
    const { onSave } = mountEditor({ preset: own, check: usesEnv(["GH_TOKEN"]) });
    expect(document.querySelector('[data-part="env-warning"]')?.textContent).toContain("GH_TOKEN");
    await vi.waitFor(() => { expect(saveOn()).toBe(true); });
    action("preset-save")?.click();
    expect(dialog("preset-secret")?.hasAttribute("open") ?? false).toBe(false);
    expect(onSave).toHaveBeenCalledTimes(1);
  });
});

describe("Test start", () => {
  it("opens the Start dialog on the form as it is, at its first place, sending nothing", async () => {
    mountEditor({ check: () => Promise.resolve(validCheck({ uses: usesFixture({ fact: ["message"] }), needsDialog: true })) });
    fill("Ask", "{{ fact.message }}");
    document.querySelector<HTMLButtonElement>('[data-place="conversation/message"]')?.click();
    document.querySelector<HTMLButtonElement>('[data-place="start"]')?.click();
    await vi.waitFor(() => { expect(action("preset-test")?.disabled).toBe(false); });
    action("preset-test")?.click();
    const open = startDialog();
    expect(open?.request).toMatchObject({
      workspace: "dev",
      place: "conversation/message",
      facts: { conversation: "‹conversation›", message: "‹message›", role: "‹role›" },
      preset: { id: "", title: "Ask", places: ["conversation/message"] },
      draft: { title: "Ask", prompt: "{{ fact.message }}", places: ["conversation/message"], syntax: "jinja" },
    });
  });
});

describe("leaving the editor", () => {
  it("goes back to the list on Escape when nothing changed, but not from a select", () => {
    const { onCancel } = mountEditor();
    escape(field("agent"));
    expect(onCancel).not.toHaveBeenCalled();
    escape(field("title"));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("asks before discarding changes: a place or an input counts", () => {
    const { onCancel } = mountEditor();
    document.querySelector<HTMLButtonElement>('[data-place="new-menu"]')?.click();
    escape(field("title"));
    expect(dialog("preset-discard")?.hasAttribute("open")).toBe(true);
    answer("preset-discard", "Keep editing")?.click();
    document.querySelector<HTMLButtonElement>('[data-place="new-menu"]')?.click();
    escape(field("title"));
    expect(onCancel).toHaveBeenCalledTimes(1);
    action("input-add")?.click();
    action("preset-cancel")?.click();
    expect(dialog("preset-discard")?.hasAttribute("open")).toBe(true);
    answer("preset-discard", "Discard")?.click();
    expect(onCancel).toHaveBeenCalledTimes(2);
  });

  it("lends the frame's crumb the editor's title and a way back that asks first, until it closes", () => {
    const { onCancel } = mountEditor();
    expect(subPlace()?.here).toBe("New prepared conversation");
    subPlace()?.back();
    expect(onCancel).toHaveBeenCalledTimes(1);
    type(text("title"), "Half done");
    subPlace()?.back();
    expect(dialog("preset-discard")?.hasAttribute("open")).toBe(true);
    unmount();
    expect(subPlace()).toBeNull();
  });
});

describe("the setup", () => {
  it("ties a select's error to that select, and draws no approval level", () => {
    const { setOptions } = mountEditor();
    setOptions({ agents: [{ name: "ghost", label: "Ghost" }], providers: [] } as unknown as ChoiceOptions);
    const agent = document.querySelector<HTMLSelectElement>('select[data-field="agent"]');
    if (agent) agent.value = "ghost";
    agent?.dispatchEvent(new Event("change", { bubbles: true }));
    setOptions({ agents: [], providers: [] } as unknown as ChoiceOptions);
    expect(agent?.getAttribute("aria-invalid")).toBe("true");
    expect(describedText(agent)).toBe("Agent ghost is not in this workspace.");
    expect(field("provider")?.getAttribute("aria-describedby")).toBeNull();
    expect(document.querySelector('[data-part="no-approval"]')?.textContent).toContain("No approval level here");
    expect(document.body.textContent).not.toMatch(/Ask every|Never ask/);
  });
});
