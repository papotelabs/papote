// @vitest-environment jsdom
// What shows while a conversation is compacted (state/conversationCompact.ts): the veil over its
// messages and composer (CompactingVeil.tsx), which counts the time and which the person may lift
// to read, the state chip (Dock.tsx) and the held composer (Composer.tsx); all of it gone once the
// compaction ends, well or not. No toast says it runs or that it is done; a failure keeps its toast.

import type { Conversation } from "@bindings/Conversation";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const fakes = vi.hoisted(() => ({
  compact: vi.fn<(conversation: string) => Promise<void>>(),
}));

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/client")>()),
  compactConversation: fakes.compact,
}));

const { compacting, compactingSince, liftVeil, runCompaction, veilLifted } = await import("../src/state/conversationCompact");
const { formatClock } = await import("../src/state/format");
const { toasts } = await import("../src/state/toasts");
const { Veiled } = await import("../src/ui/dock/CompactingVeil");
const { Composer } = await import("../src/ui/dock/Composer");
const { StateChip } = await import("../src/ui/dock/Dock");
const { setDraft } = await import("../src/state/drafts");

const conversation = {
  id: "c1", workspace: "w", title: "T", tags: [], state: "your-turn", agent: "papote.assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
} as unknown as Conversation;

/** The compaction a test left running, ended after it so the next one starts clean. */
let pending: { end: () => void; done: Promise<void> } | undefined;
let dispose: (() => void) | undefined;
afterEach(async () => {
  pending?.end();
  await pending?.done;
  pending = undefined;
  vi.useRealTimers();
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setDraft("c1", "");
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

const flush = async () => { for (let i = 0; i < 3; i++) await new Promise((r) => setTimeout(r, 0)); };

function mount(view: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view, host);
  return host;
}

/** A compaction of c1 under way, and how to end it. */
function startCompaction(): { end: () => void; fail: (error: Error) => void; done: Promise<void> } {
  let end: () => void = () => undefined;
  let fail: (error: Error) => void = () => undefined;
  fakes.compact.mockImplementation(() => new Promise<void>((resolve, reject) => { end = resolve; fail = reject; }));
  const done = runCompaction("c1");
  pending = { end: () => { end(); }, done };
  return { end: () => { end(); }, fail: (error) => { fail(error); }, done };
}

/** The toasts shown, as their text and tone. */
const shownToasts = () => toasts.list.map((t) => (t.kind === "view" ? `${t.view.tone}: ${t.view.text}` : t.kind));

/** The messages and the composer of c1 under `Veiled`, as two plain boxes. */
function mountVeiled(tokens?: number) {
  const messages = document.createElement("div");
  messages.textContent = "The messages";
  const composer = document.createElement("div");
  composer.textContent = "The composer";
  const host = mount(() => createComponent(Veiled, { conversation: "c1", tokens, messages, composer }));
  const find = (selector: string): HTMLElement => {
    const el = host.querySelector<HTMLElement>(selector);
    if (!el) throw new Error(`no ${selector}`);
    return el;
  };
  return {
    host,
    veil: find("[data-compacting-veil]"),
    messagesPart: find('[data-veiled-part="messages"]'),
    composerPart: find('[data-veiled-part="composer"]'),
    button: (action: string) => find(`[data-action="${action}"]`),
  };
}

describe("a compaction", () => {
  it("is under way for that conversation until it ends, a failure included, and keeps when it started", async () => {
    vi.useFakeTimers();
    vi.setSystemTime(1_700_000_000_000);
    expect(compactingSince("c1")).toBeNull();
    const run = startCompaction();
    expect(compacting("c1")).toBe(true);
    expect(compacting("c2")).toBe(false);
    expect(compactingSince("c1")).toBe(1_700_000_000_000);
    run.fail(new Error("provider down"));
    await run.done;
    expect(compacting("c1")).toBe(false);
    expect(compactingSince("c1")).toBeNull();
  });

  it("says nothing in a toast while it runs nor when it is done", async () => {
    const run = startCompaction();
    expect(shownToasts()).toEqual([]);
    run.end();
    await run.done;
    expect(shownToasts()).toEqual([]);
  });

  it("says a failure in a danger toast, the veil being gone by then", async () => {
    const run = startCompaction();
    run.fail(new Error("provider down"));
    await run.done;
    expect(shownToasts()).toEqual(["danger: The conversation could not be compacted: provider down"]);
  });

  it("lifts its veil only while it runs, and the next one is covered again", async () => {
    liftVeil("c1", true);
    expect(veilLifted("c1")).toBe(false);
    const run = startCompaction();
    liftVeil("c1", true);
    expect(veilLifted("c1")).toBe(true);
    run.end();
    await run.done;
    expect(veilLifted("c1")).toBe(false);
    startCompaction();
    expect(veilLifted("c1")).toBe(false);
  });
});

describe("the veil's clock", () => {
  it("counts minutes and seconds", () => {
    expect(formatClock(0)).toBe("0:00");
    expect(formatClock(999)).toBe("0:00");
    expect(formatClock(7_000)).toBe("0:07");
    expect(formatClock(23_400)).toBe("0:23");
    expect(formatClock(65_000)).toBe("1:05");
    expect(formatClock(600_000)).toBe("10:00");
    expect(formatClock(-5_000)).toBe("0:00");
  });
});

describe("the veil over a conversation being compacted", () => {
  it("is an empty polite status with nothing inert until a compaction runs", () => {
    const v = mountVeiled();
    expect(v.veil.getAttribute("role")).toBe("status");
    expect(v.veil.getAttribute("aria-live")).toBe("polite");
    expect(v.veil.dataset.compactingVeil).toBe("off");
    expect(v.veil.childNodes).toHaveLength(0);
    expect(v.messagesPart.hasAttribute("inert")).toBe(false);
    expect(v.composerPart.hasAttribute("inert")).toBe(false);
    // The veil sits between the two parts it covers, in the box they share.
    expect(v.veil.previousElementSibling).toBe(v.messagesPart);
    expect(v.veil.nextElementSibling).toBe(v.composerPart);
    expect(v.messagesPart.textContent).toBe("The messages");
    expect(v.composerPart.textContent).toBe("The composer");
  });

  it("covers the messages and the composer while the compaction runs, both inert, and goes when it ends", async () => {
    const v = mountVeiled();
    const run = startCompaction();
    expect(v.veil.dataset.compactingVeil).toBe("veil");
    expect(v.veil.querySelector('[data-turn-mark="wait"]')).not.toBeNull();
    expect(v.veil.textContent).toContain("Compacting the conversation…");
    expect(v.veil.querySelector("[data-veil-detail]")?.textContent).toBe("0:00 · usually under a minute");
    // The sliding bar measures nothing: it is kept from assistive technology, the words say it.
    expect(v.veil.querySelector('[role="progressbar"]')?.getAttribute("aria-hidden")).toBe("true");
    expect(v.button("lift-veil").textContent).toBe("Hide veil to read");
    expect(v.messagesPart.hasAttribute("inert")).toBe(true);
    expect(v.composerPart.hasAttribute("inert")).toBe(true);
    // The messages stay in place under it.
    expect(v.messagesPart.textContent).toBe("The messages");
    run.end();
    await run.done;
    expect(v.veil.dataset.compactingVeil).toBe("off");
    expect(v.veil.childNodes).toHaveLength(0);
    expect(v.messagesPart.hasAttribute("inert")).toBe(false);
    expect(v.composerPart.hasAttribute("inert")).toBe(false);
  });

  it("says how many tokens are summarised only when the context's size is known", () => {
    const known = mountVeiled(182_400);
    startCompaction();
    expect(known.veil.querySelector("[data-veil-detail]")?.textContent).toBe("~182k tokens into a summary · 0:00 · usually under a minute");
  });

  it("counts the time since the compaction started, every second, in a timer that is not announced", () => {
    vi.useFakeTimers();
    vi.setSystemTime(1_700_000_000_000);
    startCompaction();
    // Opened five seconds into the compaction: the clock starts from the compaction, not from the view.
    vi.advanceTimersByTime(5_000);
    const v = mountVeiled();
    const clock = v.veil.querySelector<HTMLElement>("[data-veil-elapsed]");
    if (!clock) throw new Error("no clock");
    expect(clock.getAttribute("role")).toBe("timer");
    expect(clock.getAttribute("aria-live")).toBe("off");
    expect(clock.textContent).toBe("0:05");
    vi.advanceTimersByTime(18_000);
    expect(clock.textContent).toBe("0:23");
    vi.advanceTimersByTime(42_000);
    expect(clock.textContent).toBe("1:05");
    expect(v.veil.querySelector("[data-veil-detail]")?.textContent).toBe("1:05 · usually under a minute");
  });

  it("is lifted by Hide veil to read: the messages read again, the composer stays held, and Show veil brings it back", async () => {
    const v = mountVeiled();
    const run = startCompaction();
    v.button("lift-veil").click();
    expect(v.veil.dataset.compactingVeil).toBe("lifted");
    expect(v.messagesPart.hasAttribute("inert")).toBe(false);
    expect(v.composerPart.hasAttribute("inert")).toBe(true);
    expect(v.host.querySelector('[data-action="lift-veil"]')).toBeNull();
    expect(v.veil.textContent).toContain("Compacting the conversation… · 0:00");
    const cover = v.button("cover-veil");
    expect(cover.textContent).toBe("Show veil");
    await flush();
    // The pressed button is gone: the focus goes to the one that undoes it.
    expect(document.activeElement).toBe(cover);
    cover.click();
    expect(v.veil.dataset.compactingVeil).toBe("veil");
    expect(v.messagesPart.hasAttribute("inert")).toBe(true);
    await flush();
    expect(document.activeElement).toBe(v.button("lift-veil"));
    // Lifted again, the end of the compaction takes the line away and the next one is covered.
    v.button("lift-veil").click();
    run.end();
    await run.done;
    expect(v.veil.dataset.compactingVeil).toBe("off");
    expect(v.composerPart.hasAttribute("inert")).toBe(false);
    startCompaction();
    expect(v.veil.dataset.compactingVeil).toBe("veil");
  });
});

describe("the state chip", () => {
  it("says Compacting… in Working's look, and keeps the conversation's state", () => {
    const host = mount(() => [
      createComponent(StateChip, { state: "your-turn" }),
      createComponent(StateChip, { state: "your-turn", compacting: true }),
      createComponent(StateChip, { state: "working" }),
    ]);
    const [plain, busy, working] = [...host.querySelectorAll<HTMLElement>("[data-state]")];
    if (!plain || !busy || !working) throw new Error("no chips");
    expect(plain.title).toBe("Your turn");
    expect(plain.hasAttribute("data-compacting")).toBe(false);
    expect(busy.title).toBe("Compacting…");
    expect(busy.textContent).toContain("Compacting…");
    expect(busy.dataset.state).toBe("your-turn");
    expect(busy.hasAttribute("data-compacting")).toBe(true);
    expect(busy.className).toBe(working.className);
    expect(busy.firstElementChild?.className).toBe(working.firstElementChild?.className);
  });
});

describe("the composer while its conversation is compacted", () => {
  it("holds Send with why, and lets go when the compaction ends", async () => {
    const host = mount(() => createComponent(Composer, { conversation }));
    const box = host.querySelector<HTMLTextAreaElement>("#composer-input");
    const send = host.querySelector<HTMLButtonElement>('[data-action="send"]');
    if (!box || !send) throw new Error("no message form");
    box.value = "Next";
    box.dispatchEvent(new InputEvent("input", { bubbles: true }));
    expect(send.disabled).toBe(false);
    const run = startCompaction();
    expect(send.disabled).toBe(true);
    expect(send.title).toBe("Wait until the conversation is compacted");
    expect(host.querySelector("output")?.textContent).toContain("being compacted");
    run.end();
    await run.done;
    await flush();
    expect(send.disabled).toBe(false);
    expect(send.title).toBe("");
    expect(host.querySelector("output")).toBeNull();
  });
});
