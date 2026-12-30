// A provider view's read the sandbox refused, the host not granted (failed.ts): no toast unless the
// person asked (Retry, Refresh); in its place, muted, what is not allowed and where to allow it,
// with Retry. The toolkit's `fail` stood in for.

import { beforeEach, describe, expect, it, vi } from "vitest";

/** The toasts the view posted. */
const told: { text: string; tone?: string }[] = [];

vi.stubGlobal("postMessage", (m: { t?: string; text?: string; tone?: string }) => {
  if (m.t === "toast") told.push({ text: m.text ?? "", ...(m.tone === undefined ? {} : { tone: m.tone }) });
});
vi.stubGlobal("addEventListener", () => undefined);

const failed = await import("../src/provider/failed.js");
const { SANDBOX_REFUSED } = await import("../src/sandboxRefusal.js");

const textOf = (node: unknown) => JSON.stringify(node);
const NOT_IN_GRANT = `${SANDBOX_REFUSED}https://status.openai.com:443 is not in the plugin's network grant`;
const BLOCKED = `${SANDBOX_REFUSED}blocked by the person: network:https://status.openai.com`;
const o = { loading: () => failed.notLoadedPart({ id: "x" }), ok: () => failed.notLoadedPart({ id: "y" }), failed: (r: string) => `Could not read the service status: ${r}` };

beforeEach(() => {
  told.length = 0;
  failed.setReadAgain(null);
  failed.setFailedPlugin(null);
});

describe("a read the sandbox refused", () => {
  it("raises no toast when the view read by itself, and one when the person asked (Retry, Refresh)", () => {
    const place = { id: "read:refused", locale: "en", retry: vi.fn() };
    failed.tellRead(place, `Could not read the service status: ${NOT_IN_GRANT}`);
    failed.tellRead(place, "Could not read.", NOT_IN_GRANT);
    expect(told).toEqual([]);
    failed.retryAction(place).run();
    expect(place.retry).toHaveBeenCalledTimes(1);
    failed.tellRead(place, "Could not read.", NOT_IN_GRANT);
    expect(told).toHaveLength(1);
    failed.tellRead(place, "Could not read.", NOT_IN_GRANT);
    expect(told).toHaveLength(1);
    failed.askedAgain();
    failed.tellRead(place, "Could not read.", NOT_IN_GRANT);
    expect(told).toHaveLength(2);
  });

  it("is told as any failure when it is no host refusal: a locked secret store keeps its words and its toast", () => {
    failed.tellRead({ id: "read:locked" }, "Could not read.", `${SANDBOX_REFUSED}the secret store is locked`);
    expect(told).toEqual([{ text: "Could not read.", tone: "danger" }]);
  });

  it("says in its place, muted, that the plugin may not reach the host and where to Grant again, with the link and Retry", () => {
    const place = { id: "read:status", locale: "en", plugin: "codex", pluginName: "Codex" };
    const part = failed.sourcePart({ state: "failed", reason: NOT_IN_GRANT }, place, o);
    expect(told).toEqual([]);
    const words = textOf(part);
    expect(words).toContain("Codex is not allowed to reach status.openai.com. To allow it, press Grant again beside it under What it may touch in ");
    expect(words).toContain('"href":"papote:settings/plugins/plugin/codex#plugin-grants"');
    expect(words).toContain("Settings › Plugins › Codex");
    expect(words).toContain("Retry");
    expect(words).not.toMatch(/danger|ui-error-state/);
    expect(part).toMatchObject({ tag: "ui-stack", children: [{ tag: "ui-text", props: { emphasis: "low", size: "small" } }, { tag: "ui-row" }] });
  });

  it("says Unblock, then Grant again, for a host the person blocked", () => {
    const words = textOf(failed.notLoadedPart({ id: "read:b", plugin: "codex", pluginName: "Codex" }, BLOCKED));
    expect(words).toContain("Codex is blocked from reaching status.openai.com. To allow it, press Unblock beside it, then Grant again, under What it may touch in ");
  });

  it("names the plugin the view registered, else says it plainly without the link", () => {
    const plain = textOf(failed.notLoadedPart({ id: "read:p" }, NOT_IN_GRANT));
    expect(plain).toContain("This plugin is not allowed to reach status.openai.com. To allow it, press Grant again beside it under What it may touch on the plugin's settings page.");
    expect(plain).not.toContain("ui-link");
    expect(textOf(failed.notLoadedPart({ id: "read:p" }, BLOCKED))).toContain("This plugin is blocked from reaching status.openai.com.");
    failed.setFailedPlugin(failed.viewPlugin({ name: "gemini" }, "gemini"));
    expect(textOf(failed.notLoadedPart({ id: "read:p" }, NOT_IN_GRANT))).toContain("papote:settings/plugins/plugin/gemini#plugin-grants");
    // A place's own plugin wins; its id stands for its name when it names none.
    expect(textOf(failed.notLoadedPart({ id: "read:p", plugin: "mistral" }, NOT_IN_GRANT))).toContain("mistral is not allowed");
  });

  it("knows the view's plugin by init's id, else its name, and its name by its title, else its name with a capital", () => {
    expect(failed.viewPlugin({ name: "codex" })).toEqual({ id: "codex", name: "Codex" });
    expect(failed.viewPlugin({ name: "codex", title: "OpenAI Codex" }, "codex-dev")).toEqual({ id: "codex-dev", name: "OpenAI Codex" });
    expect(failed.viewPlugin({ name: "claude" }, "")).toEqual({ id: "claude", name: "Claude" });
  });

  it("draws the muted not loaded for any other failure, with its toast", () => {
    const part = failed.sourcePart({ state: "failed", reason: "timeout" }, { id: "read:t", what: "Service status not loaded" }, o);
    expect(textOf(part)).toContain("Service status not loaded");
    expect(told).toHaveLength(1);
  });
});
