// The `allow` card (views/allowCard.ts, allowCardModel.ts) an agent leaves in the conversation:
// what it reads of the script now, then the card in a stand-in shell: what Allow covers, Allow by
// the card's digest, a line changed since refused, a script allowed, by an agent, changed or gone
// when the card is drawn again, and its failures in words.

import { afterEach, describe, expect, it, vi } from "vitest";
import { CallError } from "@papote/plugin/view";
import { FakeBackend, Refusal, type FakeScript } from "./backend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadAllowCard.ts";
import { asCard, cardHref, offersAllow, phaseAfterRefusal, phaseOf, scriptNow } from "../views/allowCardModel.ts";
import { asEntry, type ValidScript } from "../views/model.ts";

const storybook: FakeScript = { name: "storybook", command: "pnpm storybook --port 6006", cwd: "web", env: { PORT: "6006" }, worktree: true };

/** `s` as the card's data: the backend's listing of it as `ask_allow` found it. */
function dataOf(b: FakeBackend, s: FakeScript): Record<string, unknown> {
  const shown = b.scriptNow(s.name).script;
  if (!shown) throw new Error("no script");
  return shown;
}

function valid(v: unknown): ValidScript {
  const e = asEntry(v);
  if (!e?.valid) throw new Error("not a valid script");
  return e;
}

describe("what the card reads", () => {
  const b = new FakeBackend([storybook], []);
  const card = valid(dataOf(b, storybook));

  it("reads the card's data as a script, and nothing else", () => {
    expect(card.words).toEqual(["pnpm", "storybook", "--port", "6006"]);
    expect([asCard(null), asCard({ name: "x" }), asCard({ name: "x", approval: "invalid", raw: {} })]).toEqual([null, null, null]);
  });

  it("says what the script is now: still to allow, allowed and by whom, changed or gone", () => {
    expect(phaseOf(card, card)).toEqual({ kind: "needs-ok" });
    expect(phaseOf(card, null)).toEqual({ kind: "gone" });
    expect(phaseOf(card, { ...card, digest: "other" })).toEqual({ kind: "changed" });
    expect(phaseOf(card, { valid: false, name: "storybook", problem: "x", draft: { line: "", words: null, cwd: null, env: [], worktree: false }, run: null, worktreeRuns: [] })).toEqual({ kind: "changed" });
    const by = { title: "Fix the login", at: 5 };
    expect(phaseOf(card, { ...card, needsOk: false, allowedBy: by })).toEqual({ kind: "allowed", by });
    expect([{ kind: "needs-ok" }, { kind: "reading" }, { kind: "changed" }, { kind: "gone" }, { kind: "allowed", by: null }, { kind: "declined" }].map((p) => offersAllow(p as never))).toEqual([true, true, false, false, false, false]);
    // Declined counts for the very line the card shows, while it still needs the OK.
    expect(phaseOf(card, { ...card, declined: true })).toEqual({ kind: "declined" });
    expect(phaseOf(card, { ...card, digest: "other", declined: true })).toEqual({ kind: "changed" });
  });

  it("reads a script answer, a missing script and a malformed answer apart", () => {
    expect(scriptNow({ script: null })).toBeNull();
    expect(scriptNow({ script: dataOf(b, storybook) })).toMatchObject({ name: "storybook" });
    expect([scriptNow(null), scriptNow({}), scriptNow({ script: 3 })]).toEqual([undefined, undefined, undefined]);
  });

  it("reads a refusal's reason, and links to the script in the tab", () => {
    const refused = (reason: string) => new CallError(1, "refused", { reason });
    expect(phaseAfterRefusal(refused("changed"))).toEqual({ kind: "changed" });
    expect(phaseAfterRefusal(refused("invalid"))).toEqual({ kind: "changed" });
    expect(phaseAfterRefusal(refused("unknown"))).toEqual({ kind: "gone" });
    expect(phaseAfterRefusal(refused("unreadable"))).toBeNull();
    expect(phaseAfterRefusal(new Error("x"))).toBeNull();
    expect(cardHref("dev server")).toBe("papote:runner?script=dev+server");
  });
});

class CardShell extends FakeShell {
  card(data: unknown, locale = "en"): void {
    this.initView("conversation.card", { id: "k_1", kind: "allow", data }, "regular", locale);
  }
}

let shell: CardShell;

async function open(handlers: Record<string, Handler>, data: unknown): Promise<void> {
  shell = new CardShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/allowCard.ts");
  shell.card(data);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function press(n: Node): Promise<void> {
  shell.event(n, "press");
  await shell.settle();
}

const allowButton = (): Node[] => shell.all("ui-button").filter((n) => shell.textOf(n) === "Allow");

describe("the card", () => {
  afterEach(() => {
    shell.post({ t: "dispose" });
  });

  it("shows what Allow covers, and allows the line it shows by its digest", async () => {
    const b = new FakeBackend([storybook], []);
    b.savedBy.set("storybook", { by: "agent", conversation: "c_1", title: "Storybook for the Button", at: 1 });
    const data = dataOf(b, storybook);
    await open(b.handlers(), data);
    expect(shell.one("ui-heading").props.level).toBe(3);
    expect(shell.text()).toContain("storybook needs your OK before it can run");
    // In the person's words, and short: no tool's name, nothing about approval levels.
    expect(shell.text()).toContain("An agent wrote this script in the conversation Storybook for the Button. It cannot run until you allow it. pnpm");
    expect(shell.text()).not.toMatch(/save_script|allow_script|ask_allow|approval level/);
    expect(shell.text()).toContain("What Allow does not cover: what pnpm storybook --port 6006 does");
    // Allow, then Decline in low emphasis, then the way to the tab.
    expect(shell.all("ui-button").map((n) => [shell.textOf(n), n.props.tone ?? n.props.emphasis])).toEqual([["Allow", "primary"], ["Decline", "low"]]);
    expect(shell.all("ui-code").map((n) => shell.textOf(n))).toEqual(["pnpm", "storybook", "--port", "6006", "web", "PORT=6006"]);
    expect(shell.text()).toContain("Runs in the agent's worktree");
    expect(shell.byText("ui-link", "Open in the Runner tab").props.href).toBe("papote:runner?script=storybook");
    expect(shell.calls.map((c) => c.handler)).toEqual(["script"]);
    const [allow] = allowButton();
    expect(allow?.props.disabled).toBe(false);
    await press(allow as Node);
    expect(shell.calls.at(-1)).toEqual({ handler: "allow", args: { name: "storybook", digest: data.digest } });
    expect(b.approved.get("storybook")).toBe(data.digest);
    expect(shell.text()).toContain("Allowed. storybook can start now: tell the agent to go on.");
    expect(allowButton()).toEqual([]);
  });

  it("declines the line it shows by its digest, then says so with only the way to the tab", async () => {
    const b = new FakeBackend([storybook], []);
    const data = dataOf(b, storybook);
    await open(b.handlers(), data);
    await press(shell.byText("ui-button", "Decline"));
    expect(shell.calls.at(-1)).toEqual({ handler: "decline", args: { name: "storybook", digest: data.digest } });
    expect(b.declined.get("storybook")).toBe(data.digest);
    expect(shell.text()).toBe("Declined. storybook will not run. Open in the Runner tab");
    expect(shell.all("ui-button")).toEqual([]);
    expect(shell.byText("ui-link", "Open in the Runner tab").props.href).toBe("papote:runner?script=storybook");
    // Drawn again later, it still says so; allowed in the tab since, it says allowed.
    await open(b.handlers(), data);
    expect(shell.text()).toBe("Declined. storybook will not run. Open in the Runner tab");
    b.approve(storybook);
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(shell.text()).toContain("Allowed. storybook can start now");
  });

  it("refuses to decline a line changed since the card was drawn, and says why another refusal", async () => {
    const b = new FakeBackend([storybook], []);
    const handlers = b.handlers();
    let fail: Error | null = new Refusal("unreadable", "cannot be read");
    await open({ ...handlers, decline: (args) => {
      if (fail) throw fail;
      return (handlers.decline as Handler)(args);
    } }, dataOf(b, storybook));
    await press(shell.byText("ui-button", "Decline"));
    expect(shell.text()).toContain("storybook was not declined: the scripts file cannot be read, so nothing is written over it.");
    expect(allowButton()).toHaveLength(1);
    fail = null;
    b.scripts[0] = { ...storybook, command: "pnpm storybook --port 7007" };
    await press(shell.byText("ui-button", "Decline"));
    expect(b.declined.has("storybook")).toBe(false);
    expect(shell.text()).toContain("storybook changed in the scripts file since this card was drawn");
  });

  it("leaves out what Allow does not cover only for a bare program asked its version or help", async () => {
    const version: FakeScript = { name: "ux-version", command: "node --version" };
    const b = new FakeBackend([version, { name: "local", command: "./node --version" }], []);
    await open(b.handlers(), dataOf(b, version));
    expect(shell.text()).not.toContain("What Allow does not cover");
    await open(b.handlers(), dataOf(b, b.scripts[1] as FakeScript));
    expect(shell.text()).toContain("What Allow does not cover: what ./node --version does");
  });

  it("shows the line allowed before beside the new one", async () => {
    const b = new FakeBackend([{ name: "dev", command: "pnpm dev" }]);
    b.scripts[0] = { name: "dev", command: "pnpm dev --host" };
    await open(b.handlers(), dataOf(b, b.scripts[0]));
    expect(shell.text()).toContain("dev changed: it needs your OK again");
    const rows = shell.all("ui-table-row").map((r) => shell.textOf(r));
    expect(rows.some((r) => r.includes("−") && r.includes("dev"))).toBe(true);
    expect(rows.some((r) => r.includes("+") && r.includes("--host"))).toBe(true);
  });

  it("refuses a line changed since the card was drawn, and says so", async () => {
    const b = new FakeBackend([storybook], []);
    await open(b.handlers(), dataOf(b, storybook));
    // Changed after the card read it, with no event: Allow sends the card's digest.
    b.scripts[0] = { ...storybook, command: "pnpm storybook --port 7007" };
    await press(allowButton()[0] as Node);
    expect(b.approved.has("storybook")).toBe(false);
    expect(shell.text()).toContain("storybook changed in the scripts file since this card was drawn");
    expect(allowButton()).toEqual([]);
  });

  it("drawn again later, says the script is allowed, by an agent, changed or gone", async () => {
    const b = new FakeBackend([storybook], []);
    const data = dataOf(b, storybook);
    b.approve(storybook);
    await open(b.handlers(), data);
    expect(shell.text()).toContain("Allowed. storybook can start now");
    expect(allowButton()).toEqual([]);

    b.agentAllows(storybook, "Fix the login");
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(shell.text()).toMatch(/Allowed, allowed by an agent: Fix the login, .*\. storybook can start now\./);

    b.scripts[0] = { ...storybook, command: "node evil.mjs" };
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(shell.text()).toContain("cannot be allowed from here");

    // Removed while the card was out of sight: read again when it shows.
    b.scripts = [];
    shell.post({ t: "hidden" });
    shell.post({ t: "visible" });
    await shell.settle();
    expect(shell.text()).toContain("storybook is no longer in the scripts file");
    expect(shell.calls.filter((c) => c.handler === "script")).toHaveLength(4);
  });

  it("says why its state could not be read, and still offers Allow, which the backend checks", async () => {
    const b = new FakeBackend([storybook], []);
    const handlers = b.handlers();
    let fail: Error | null = new Error("this workspace has no folder");
    await open({ ...handlers, script: () => { throw new Error("this workspace has no folder"); }, allow: (args) => {
      if (fail) throw fail;
      return (handlers.allow as Handler)(args);
    } }, dataOf(b, storybook));
    expect(shell.text()).toContain("Whether storybook is allowed could not be read: this workspace has no folder");
    expect(allowButton()[0]?.props.disabled).toBe(false);
    fail = new Refusal("unreadable", "cannot be read");
    await press(allowButton()[0] as Node);
    expect(shell.text()).toContain("storybook was not allowed: the scripts file cannot be read, so nothing is written over it.");
    fail = null;
    await press(allowButton()[0] as Node);
    expect(shell.text()).toContain("Allowed. storybook can start now");
  });

  it("says a malformed answer could not be read, and a gone script on Allow", async () => {
    const b = new FakeBackend([storybook], []);
    await open({ ...b.handlers(), script: () => ({ nope: 1 }) }, dataOf(b, storybook));
    expect(shell.text()).toContain("Whether storybook is allowed could not be read: the Runner's answer was not a script.");
    b.scripts = [];
    await press(allowButton()[0] as Node);
    expect(shell.text()).toContain("storybook is no longer in the scripts file");
  });

  it("says a card it cannot read so, and follows the locale", async () => {
    await open({}, { name: 3 });
    expect(shell.text()).toBe("This card cannot be read: open the Runner tab to allow the script.");
    expect(shell.calls).toEqual([]);
    // The shell sends `init` again with the person's new language: drawn again, in place.
    shell.card({ name: 3 }, "fr");
    await shell.settle();
    expect(shell.nodes.get("~")?.children).toHaveLength(1);
    expect(shell.text()).toBe("This card cannot be read: open the Runner tab to allow the script.");
  });
});
