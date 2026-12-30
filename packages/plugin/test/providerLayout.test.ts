// `@papote/plugin/provider`'s one layout (layout.ts: the status line, the pills, the links, the CLI
// that is not ready) and its failed reads (failed.ts: a toast told once, a muted "not loaded" with
// Retry), with the toolkit's `fail` stood in for.

import { beforeEach, describe, expect, it, vi } from "vitest";

/** The toasts the view posted, as `fail` sent them. */
const told: { text: string; options: { id?: string; action?: { label: string } } }[] = [];

vi.stubGlobal("postMessage", (m: { t?: string; id?: string; text?: string; action?: { label: string } }) => {
  if (m.t === "toast") told.push({ text: m.text ?? "", options: { ...(m.id === undefined ? {} : { id: m.id }), ...(m.action ? { action: m.action } : {}) } });
});
vi.stubGlobal("addEventListener", () => undefined);

const { Region } = await import("../src/view/index.js");
const layout = await import("../src/provider/layout.js");
const failed = await import("../src/provider/failed.js");
const shared = await import("../src/provider/shared.js");
const { drawSource } = await import("../src/provider/tab.js");

const textOf = (node: unknown) => JSON.stringify(node);

beforeEach(() => {
  told.length = 0;
  failed.setReadAgain(null);
});

describe("the one layout", () => {
  it("draws the status line as a pill with its words, and a quiet label before it when named", () => {
    const bare = layout.statusLine({ state: "succeeded" }, "All systems operational");
    expect(bare).toMatchObject({ tag: "ui-row", children: [{ tag: "ui-status", props: { state: "succeeded" } }] });
    const named = layout.statusLine({ state: "warning" }, "Degraded", "API status");
    expect(named.props).toMatchObject({ wrap: true });
    expect(named.children).toMatchObject([{ tag: "ui-text", props: { size: "small", emphasis: "low" } }, { tag: "ui-status" }]);
    expect(layout.statusLine({ state: "error" }, "Down", "")).toMatchObject({ children: [{ tag: "ui-status" }] });
  });

  it("says the overall state in the view's words when all is well, else the page's own", () => {
    expect(textOf(layout.overallLine({ indicator: "none", description: "x" }, "All good"))).toContain("All good");
    const minor = layout.overallLine({ indicator: "minor", description: "Slow API" }, "All good", "Services");
    expect(textOf(minor)).toContain("Slow API");
    expect(textOf(minor)).toContain('"state":"warning"');
    expect(textOf(layout.overallLine({ indicator: "major" }, "All good"))).toContain("major");
  });

  it("gives one heading size, underlined links and sentences with their full stop", () => {
    expect(layout.panelHeading("Services")).toMatchObject({ tag: "ui-heading", props: {} });
    expect(layout.providerLink("https://a.example", "A").props).toEqual({ href: "https://a.example" });
    expect(layout.sentenceText(" No model ")).toMatchObject({ tag: "ui-text", props: {}, children: [{ data: "No model." }] });
    expect(layout.sentenceText("Done.", { size: "small" }).props).toEqual({ size: "small" });
  });

  it("has one pill for what is not set up, and one for a key not found", () => {
    expect(textOf(shared.setUpBadge("en"))).toContain("Not set up");
    expect(shared.setUpBadge("en", "noKey")).toMatchObject({ tag: "ui-status", props: { state: "warning", icon: "key-round" } });
    expect(textOf(shared.setUpBadge("en", "noKey"))).toContain("No key found");
    expect(shared.notSetUpBadge("en").props).toEqual(shared.setUpBadge("en").props);
  });

  it("draws what is not set up compact, as it sits in a card", () => {
    expect(shared.notSetUp({ title: "No key yet", icon: "key-round" }, ["Set it."]).props).toEqual({ title: "No key yet", icon: "key-round", compact: true });
  });
});

describe("a CLI that is not ready", () => {
  const o = {
    locale: "en", plugin: "codex", program: "codex", name: "the Codex CLI", title: "No Codex CLI yet", icon: "square-terminal",
    install: { command: "npm install -g @openai/codex", guide: { href: "https://github.com/openai/codex", label: "github.com/openai/codex" } },
    settingsLabel: "Settings › Plugins › Codex",
  };
  const words = (nodes: unknown) => textOf(nodes);

  it("links to What it may touch on the plugin's settings page", () => {
    expect(layout.grantsLink("codex")).toBe("papote:settings/plugins/plugin/codex#plugin-grants");
  });

  it("missing: install it, then Detect again; not granted: Grant again beside program:x; in the tab's compact empty state", () => {
    const missing = layout.cliEmpty({ ...o, state: "missing" });
    expect(missing).toMatchObject([{ tag: "ui-empty", props: { title: "No Codex CLI yet", icon: "square-terminal", compact: true } }]);
    expect(words(missing)).toContain("then press Detect again, under What it may touch in");
    expect(words(missing)).toContain("npm install -g @openai/codex");
    expect(words(missing)).toContain("papote:settings/plugins/plugin/codex#plugin-grants");
    expect(words(missing)).not.toMatch(/danger|ui-error-state/);
    const notGranted = words(layout.cliEmpty({ ...o, state: "notGranted" }));
    expect(notGranted).toContain("then press Grant again beside");
    expect(notGranted).toContain("program:codex");
    // Granted but not found is `missing`, with its own sentence: not granted never says Detect again.
    expect(notGranted).not.toContain("Detect again");
  });

  it("blocked: Unblock, then Grant again, under its own title", () => {
    const blocked = layout.cliEmpty({ ...o, state: "blocked" });
    expect(blocked).toMatchObject([{ props: { title: "The codex program is blocked" } }]);
    expect(words(blocked)).toContain("press Unblock beside");
    expect(words(blocked)).toContain("then Grant again");
  });

  it("short, for a panel: the Not set up pill and one line, each state", () => {
    for (const state of ["missing", "notGranted", "blocked"] as const) {
      const short = layout.cliEmpty({ ...o, state }, true);
      expect(short).toMatchObject([{ tag: "ui-status" }, { tag: "ui-text", props: { size: "small" } }]);
      expect(words(short)).toContain("What it may touch");
      expect(words(short)).not.toContain("Refresh here");
    }
  });
});

describe("a read that failed", () => {
  const place = { id: "read:cli", what: "Codex CLI not loaded", locale: "en" };

  it("is a toast with Retry, told once until it changes or the person asks again, and a muted line in its place", () => {
    const retry = vi.fn();
    failed.tellRead({ ...place, retry }, "Could not read the CLI.");
    failed.tellRead({ ...place, retry }, "Could not read the CLI.");
    expect(told).toHaveLength(1);
    expect(told[0]).toMatchObject({ text: "Could not read the CLI.", options: { id: "read:cli", action: { label: "Retry" } } });
    failed.tellRead({ ...place, retry }, "Could not read the CLI: timeout.");
    expect(told).toHaveLength(2);
    // Retry runs the read, and its failure, the same again, is told again.
    failed.retryAction({ ...place, retry }).run();
    expect(retry).toHaveBeenCalledTimes(1);
    failed.tellRead({ ...place, retry }, "Could not read the CLI: timeout.");
    expect(told).toHaveLength(3);
    // Worked: the next failure is a new one.
    failed.tellRead(place, null);
    failed.tellRead(place, "Could not read the CLI: timeout.");
    expect(told).toHaveLength(4);
    const part = failed.notLoadedPart(place);
    expect(textOf(part)).toContain("Codex CLI not loaded");
    expect(textOf(part)).toContain("Retry");
  });

  it("is told again after a Refresh (askedAgain)", () => {
    const p = { id: "read:again", locale: "en" };
    failed.tellRead(p, "Gone.");
    failed.tellRead(p, "Gone.");
    expect(told).toHaveLength(1);
    failed.askedAgain();
    failed.tellRead(p, "Gone.");
    expect(told).toHaveLength(2);
  });

  it("Retry reads everything again when the place names no read of its own; nothing before the view registered one", () => {
    const all = vi.fn();
    failed.retryAction({ id: "read:none" }).run();
    failed.setReadAgain(all);
    const action = failed.retryAction({ id: "read:none" });
    expect(action.label).toBe("Retry");
    action.run();
    expect(all).toHaveBeenCalledTimes(1);
    expect(textOf(failed.notLoadedPart({ id: "read:none" }))).toContain("Not loaded");
  });

  it("draws a source by its state: loading, read, or not loaded", () => {
    const o = { loading: () => layout.panelHeading("…"), ok: (v: string) => layout.sentenceText(v), failed: (r: string) => `Failed: ${r}` };
    const p = { id: "read:part", what: "Part not loaded" };
    expect(failed.sourcePart({ state: "loading" }, p, o).tag).toBe("ui-heading");
    expect(textOf(failed.sourcePart({ state: "failed", reason: "x" }, p, o))).toContain("Part not loaded");
    expect(told.at(-1)?.text).toBe("Failed: x");
    expect(textOf(failed.sourcePart({ state: "ok", value: "Fine" }, p, o))).toContain("Fine.");
  });

  it("names its toast by the place's reading words in a tab, unless the plugin names it", () => {
    const region = new Region();
    const s = { locale: "en", t: () => "Reading the Codex CLI…" };
    const done = (v: string) => layout.sentenceText(v);
    drawSource(region, { state: "failed", reason: "x" }, s, done, (r) => `F ${r}`);
    expect(told.at(-1)?.options.id).toBe("read:Reading the Codex CLI…");
    drawSource(region, { state: "failed", reason: "y" }, s, done, (r) => `F ${r}`, { id: "read:own", what: "CLI not loaded" });
    expect(told.at(-1)?.options.id).toBe("read:own");
  });
});
