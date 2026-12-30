// @vitest-environment jsdom
// The consent layer: while plugin code shares the window, a waiting consent card of the open
// conversation is drawn in Papote's own panel (a closed shadow root in the top layer) and the
// transcript keeps one line; a plugin's style sheet, a removal of the host or a change of its
// attributes do not take it away, and only a trusted, uncovered press answers
// (wiki: Plugin sandbox › The line).

import type { Card } from "@bindings/Card";
import type { ConversationSnapshot } from "@bindings/ConversationSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, onTestFinished, vi } from "vitest";

const hoisted = vi.hoisted(() => {
  window.history.replaceState(null, "", "/?c=c1");
  const snapshot: { value: unknown } = { value: undefined };
  return { snapshot };
});
const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
const revealSecret = vi.hoisted(() => vi.fn<(card: string, action: string) => Promise<string>>(() => Promise.resolve("hunter2-value")));
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  answerCard,
  useConversation: () => () => ({ status: "ready", error: null, errorCode: null, data: hoisted.snapshot.value }),
}));
vi.mock("../src/state/secrets", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  revealSecret,
  useSecrets: () => () => ({ status: "ready", error: null, errorCode: null, data: { status: { locked: false } } }),
}));

import { CardView } from "../src/ui/cards/CardView";
import { ConsentLayer } from "../src/ui/consent/ConsentLayer";
import { PRESS_REFUSED, type PressDeps } from "../src/ui/consent/consentGuard";
import { pageViewMounted, resetPluginCodeRanForTests } from "../src/state/pageViews";

function card(over: Record<string, unknown> = {}): Card {
  return {
    id: "k_01",
    conversationId: "c1",
    owner: "papote",
    toolCallId: null,
    turnId: "t",
    createdAt: 0,
    settledAt: null,
    kind: "confirmation",
    status: "pending",
    data: { source: "agent", action: "Delete the build folder", details: "", why: "hard-to-undo" },
    outcome: null,
    fallback: "Confirm: Delete the build folder",
    ...over,
  } as unknown as Card;
}

function secretCard(): Card {
  return card({ kind: "secret", status: null, data: { label: "API key", secret: "secret:demo/api" }, fallback: "API key" });
}

function snapshotWith(cards: Card[]): ConversationSnapshot {
  return {
    conversation: { id: "c1", workspace: null, agent: "assistant", title: "Test" },
    messages: {},
    cards: Object.fromEntries(cards.map((c) => [c.id, c])),
    turns: {},
  } as unknown as ConversationSnapshot;
}

let dispose: (() => void) | undefined;
let release: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  release?.();
  release = undefined;
  resetPluginCodeRanForTests();
  document.body.innerHTML = "";
  for (const s of Array.from(document.head.querySelectorAll("style"))) s.remove();
  answerCard.mockClear();
});

const flush = () => new Promise((r) => setTimeout(r, 0));

/** The transcript's card and the layer, with a page view mounted unless `on` is false. */
/** The layer the last `mount` drew, for the checks below. */
const current: { root?: ShadowRoot; host?: HTMLElement } = {};

function mount(c: Card, opts: { on?: boolean; guard?: Partial<PressDeps> } = {}) {
  if (opts.on !== false) release = pageViewMounted();
  hoisted.snapshot.value = snapshotWith([c]);
  const transcript = document.createElement("div");
  document.body.append(transcript);
  dispose = render(
    () => [
      createComponent(CardView, { card: c, settings: null, workspace: null }),
      createComponent(ConsentLayer, { guard: opts.guard, probe: (r: ShadowRoot) => { current.root = r; } }),
    ],
    transcript,
  );
  const root = current.root;
  const host = document.querySelector<HTMLElement>("[data-papote-consent]");
  if (!root || !host) throw new Error("the consent layer was not mounted");
  current.host = host;
  return { transcript, root, host };
}

/**
 * Checks that pass in a DOM without layout: trusted, visible, the button of `action` under the
 * point in the root, and on top in the page the host, or what `cover` answers.
 */
function passing(action: string, cover: () => Element | null = () => null): Partial<PressDeps> {
  return {
    trusted: () => true,
    visible: () => true,
    rootHit: () => {
      const b = current.root?.querySelector(`[data-action="${action}"]`);
      return b ? [b] : [];
    },
    pageHit: () => {
      const top = cover() ?? current.host;
      return top ? [top] : [];
    },
  };
}

describe("with a page view mounted", () => {
  it("draws a waiting confirmation in the layer and one line in the transcript", () => {
    const { transcript, root, host } = mount(card());
    const frame = transcript.querySelector('[data-card="k_01"]');
    expect(frame?.getAttribute("data-kind")).toBe("confirmation");
    expect(frame?.querySelector("[data-consent-placeholder]")?.textContent).toBe("Answer below in Papote's consent panel.");
    expect(transcript.querySelector('[data-action="confirm"]')).toBeNull();
    expect(transcript.textContent).not.toContain("Delete the build folder");

    const region = root.querySelector("section[data-consent-panel]");
    expect(region?.textContent).toContain("Papote is asking");
    expect(region?.textContent).toContain("Drawn by Papote, not by a plugin.");
    const name = region?.getAttribute("aria-labelledby") ?? "";
    expect(root.getElementById(name)?.textContent).toBe("Papote is asking");
    expect(root.querySelector('[data-card="k_01"] [data-action="confirm"]')).not.toBeNull();
    expect(root.textContent).toContain("Delete the build folder");
    expect(host.getAttribute("popover")).toBe("manual");
    expect(host.style.getPropertyValue("display")).toBe("block");
    expect(host.style.getPropertyPriority("display")).toBe("important");
  });

  it("keeps a settled confirmation in the transcript, as before", () => {
    const { transcript, root } = mount(card({ status: "answered", outcome: { choice: "confirm" } }));
    expect(transcript.querySelector("[data-consent-placeholder]")).toBeNull();
    expect(root.querySelector("[data-consent-panel]")).toBeNull();
  });

  it("keeps a hostile plugin style sheet out of the layer", async () => {
    const app = document.createElement("style");
    app.setAttribute("data-vite-dev-id", "/src/styles/app.css");
    app.textContent = ".app-rule { color: red; }";
    document.head.append(app);
    const { root, host } = mount(card());
    const evil = document.createElement("style");
    evil.setAttribute("data-plugin-style", "evil:ui/evil.css");
    evil.textContent = "* { display: none !important; visibility: hidden !important; opacity: 0 !important }";
    document.head.append(evil);
    await flush();

    // jsdom has no adopted sheets: the layer then copies into style elements of the root.
    const adopted = "adoptedStyleSheets" in root ? root.adoptedStyleSheets : [];
    const copied = [
      ...Array.from(adopted, (s) => Array.from(s.cssRules, (r) => r.cssText).join("\n")),
      ...Array.from(root.querySelectorAll("style"), (s) => s.textContent),
    ].join("\n");
    expect(copied).toContain(".app-rule");
    expect(copied).not.toContain("display: none");
    expect(root.textContent).toContain("Delete the build folder");
    for (const property of ["display", "visibility", "opacity", "position", "z-index", "pointer-events", "transform"]) {
      expect(host.style.getPropertyPriority(property)).toBe("important");
    }
    expect(host.style.getPropertyValue("visibility")).toBe("visible");
    expect(host.style.getPropertyValue("opacity")).toBe("1");
  });

  it("puts the host back when it is removed", async () => {
    const { host, root } = mount(card());
    host.remove();
    await flush();
    expect(host.parentNode).toBe(document.body);
    expect(root.querySelector('[data-action="confirm"]')).not.toBeNull();
  });

  it("undoes a change of the host's attributes", async () => {
    const { host } = mount(card());
    host.setAttribute("style", "display: none");
    host.setAttribute("hidden", "");
    host.setAttribute("inert", "");
    host.removeAttribute("popover");
    host.removeAttribute("data-papote-consent");
    await flush();
    expect(host.getAttribute("data-papote-consent")).toBe("");
    expect(host.style.getPropertyValue("display")).toBe("block");
    expect(host.style.getPropertyPriority("display")).toBe("important");
    expect(host.hasAttribute("hidden")).toBe(false);
    expect(host.hasAttribute("inert")).toBe(false);
    expect(host.getAttribute("popover")).toBe("manual");
  });

  it("answers a trusted, uncovered press, through the root's own event delegation", async () => {
    const mounted = mount(card(), { guard: passing("confirm") });
    // The document sees a press inside the closed root as one on the host: Solid's delegation on
    // the document alone could not reach the card's button.
    const seen: EventTarget[] = [];
    const onDocument = (e: Event) => { seen.push(e.composedPath()[0] ?? document); };
    document.addEventListener("click", onDocument);
    mounted.root.querySelector<HTMLButtonElement>('[data-action="confirm"]')?.click();
    document.removeEventListener("click", onDocument);
    await flush();
    expect(seen).toEqual([mounted.host]);
    expect(answerCard).toHaveBeenCalledTimes(1);
    expect(answerCard).toHaveBeenCalledWith("k_01", { kind: "confirmation", choice: "confirm" });
    expect(mounted.root.querySelector("[data-consent-refused]")).toBeNull();
  });

  it("refuses a press when an injected overlay covers the button, and says so in the card", async () => {
    const overlay = document.createElement("div");
    overlay.setAttribute("style", "position: fixed; inset: 0; z-index: 2147483647");
    const mounted = mount(card(), { guard: passing("confirm", () => overlay) });
    document.body.append(overlay);
    mounted.root.querySelector<HTMLButtonElement>('[data-action="confirm"]')?.click();
    await flush();
    expect(answerCard).not.toHaveBeenCalled();
    const said = mounted.root.querySelector('[data-consent-card="k_01"] [data-consent-refused]');
    expect(said?.textContent).toBe(PRESS_REFUSED);
    expect(said?.getAttribute("aria-live")).toBe("polite");
  });

  it("refuses an untrusted click (a script's dispatchEvent)", async () => {
    const { root } = mount(card(), { guard: { ...passing("confirm"), trusted: (e) => e.isTrusted } });
    root.querySelector('[data-action="confirm"]')?.dispatchEvent(new MouseEvent("click", { bubbles: true, composed: true, cancelable: true, detail: 1 }));
    await flush();
    expect(answerCard).not.toHaveBeenCalled();
    expect(root.querySelector("[data-consent-refused]")?.textContent).toBe(PRESS_REFUSED);
  });

  it("draws a secret card only in the layer: its value is never in the transcript", async () => {
    const focus = vi.spyOn(document, "hasFocus").mockReturnValue(true);
    onTestFinished(() => { focus.mockRestore(); });
    const mounted = mount(secretCard(), { guard: passing("secret-show") });
    expect(mounted.transcript.querySelector("[data-consent-placeholder]")).not.toBeNull();
    expect(mounted.transcript.querySelector("[data-secret-value]")).toBeNull();
    mounted.root.querySelector<HTMLButtonElement>('[data-action="secret-show"]')?.click();
    await flush();
    await flush();
    expect(revealSecret).toHaveBeenCalledWith("k_01", "show");
    expect(mounted.root.querySelector("[data-secret-value]")?.textContent).toContain("hunter2-value");
    expect(document.body.textContent).not.toContain("hunter2-value");
    expect(mounted.transcript.textContent).not.toContain("secret:demo/api");
  });
});

describe("with no interface change and no page view", () => {
  it("draws the card in the transcript exactly as before, and the layer stays idle", () => {
    const { transcript, root, host } = mount(card(), { on: false });
    expect(transcript.querySelector("[data-consent-placeholder]")).toBeNull();
    expect(transcript.querySelector('[data-action="confirm"]')).not.toBeNull();
    expect(root.querySelector("[data-consent-panel]")).toBeNull();
    expect(host.style.getPropertyValue("display")).toBe("none");
  });

  it("answers from the transcript as before", async () => {
    const { transcript } = mount(card(), { on: false });
    transcript.querySelector<HTMLButtonElement>('[data-action="confirm"]')?.click();
    await flush();
    expect(answerCard).toHaveBeenCalledWith("k_01", { kind: "confirmation", choice: "confirm" });
  });
});
