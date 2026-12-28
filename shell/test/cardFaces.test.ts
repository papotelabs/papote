// @vitest-environment jsdom
// What a card says on its face (UX batch 5, cards): one head for every kind, with its badge in
// words and Explain's "?" together at its end; no kind id, MIME type or model id shown; the
// turn-failed card titled by its reason, with Stop and compact for a conversation too long.

import type { Card } from "@bindings/Card";
import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const answerCard = vi.hoisted(() => vi.fn<(id: string, answer: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), answerCard }));
const stopAndCompact = vi.hoisted(() => vi.fn(async (_id: string, stop: () => Promise<boolean>) => { await stop(); }));
vi.mock("../src/state/compactAfterStop", async (importOriginal) => ({ ...(await importOriginal<object>()), stopAndCompact }));

import { AskerContext } from "../src/ui/cards/askerContext";
import { CardView } from "../src/ui/cards/CardView";
import { cardBadge } from "../src/ui/cards/cardWords";
import { fileKind } from "../src/state/fileCardStrings";

function card(kind: string, data: unknown, over: Record<string, unknown> = {}): Card {
  return {
    id: "k1", conversationId: "c1", owner: "papote", toolCallId: null, turnId: "t", createdAt: Date.now(), settledAt: null,
    kind, status: "pending", data, outcome: null, fallback: `${kind} fallback`, ...over,
  } as unknown as Card;
}

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(c: Card): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(
    () => createComponent(AskerContext.Provider, {
      value: () => null,
      get children(): JSX.Element { return createComponent(CardView, { card: c, settings: null, workspace: null }); },
    }),
    host,
  );
  return host;
}

const badgeOf = (host: HTMLElement) => host.querySelector("[data-card-badge]")?.textContent;

describe("a card's head", () => {
  it("holds the badge and Explain's \"?\" together, after the title", () => {
    const host = mount(card("turn-failed", { reason: "other", provider: "demo", model: "demo", message: "boom" }));
    const head = host.querySelector("[data-card-head]");
    const badge = head?.querySelector("[data-card-badge]");
    expect(badge?.parentElement?.querySelector("[data-explain]")).not.toBeNull();
    expect(head?.children.length).toBe(3);
    // The frame draws no "?" of its own beside the card.
    expect(host.querySelectorAll("[data-explain]").length).toBe(1);
  });

  it("says what the card is in words, never its kind's id or Papote's name", () => {
    expect(badgeOf(mount(card("turn-failed", { reason: "other", provider: "demo", model: "demo", message: "" })))).toBe("Turn stopped");
    dispose?.();
    expect(badgeOf(mount(card("secret", { label: "API key", secret: "secret:dice/key" }, { status: null })))).toBe("Secret");
    dispose?.();
    const note = mount(card("notification", { title: "Hi", body: "there" }, { status: null }));
    expect(note.textContent).toContain("Notification");
    expect(note.textContent).not.toContain("· Papote");
  });

  it("names a kind this shell does not draw, and a plugin's card outside any workspace, in words", () => {
    const unknown = mount(card("brand-new", {}));
    expect(badgeOf(unknown)).toBe("Card");
    expect(unknown.textContent).not.toContain("brand-new ·");
    dispose?.();
    const plugin = mount(card("dice", {}, { owner: "demo" }));
    expect(badgeOf(plugin)).toBe("Plugin");
    expect(plugin.textContent).not.toContain("dice ·");
    expect(plugin.textContent).not.toContain("· demo");
  });

  it("maps every core kind to words", () => {
    expect(cardBadge("question")).toBe("Question");
    expect(cardBadge("permission-refused")).toBe("Permission");
    expect(cardBadge("plugin")).toBe("Plugin");
    expect(cardBadge("constructor")).toBe("Card");
  });
});

describe("the file card", () => {
  it("says a file's kind in words, not its MIME type", () => {
    const file = { attachment: "a1", name: "notes.txt", path: "notes.txt", mime: "text/plain", bytes: 2048, image: false };
    const host = mount(card("file", { files: [file], caption: null }, { status: null }));
    expect(host.textContent).toContain("Text");
    expect(host.textContent).not.toContain("text/plain");
    expect(badgeOf(host)).toBe("File");
  });

  it("reads the common types", () => {
    expect(fileKind("application/pdf")).toBe("PDF");
    expect(fileKind("image/png")).toBe("Image");
    expect(fileKind("text/markdown; charset=utf-8")).toBe("Markdown");
    expect(fileKind("application/vnd.api+json")).toBe("JSON");
    expect(fileKind("application/zip")).toBe("Archive");
    expect(fileKind("application/x-python")).toBe("Code");
    expect(fileKind("text/csv")).toBe("Table (CSV)");
    expect(fileKind("text/html")).toBe("Web page");
    expect(fileKind("audio/ogg")).toBe("Audio");
    expect(fileKind("video/mp4")).toBe("Video");
    expect(fileKind("font/woff2")).toBe("Font");
    expect(fileKind("application/octet-stream")).toBe("File");
    expect(fileKind("")).toBe("File");
  });
});

describe("the turn-failed card", () => {
  const failed = (reason: string) => card("turn-failed", { reason, provider: "anthropic", model: "claude-opus-5-5", message: "too long" });

  it("is titled by why the turn stopped, and names the provider and model in words", () => {
    const host = mount(failed("rate-limit"));
    expect(host.querySelector("[data-card-head]")?.textContent).toContain("Rate limit reached");
    expect(host.querySelector('[data-turn-failed="model"]')?.textContent).toBe("Anthropic · Opus 5.5");
    expect(host.querySelector('[data-action="stop-and-compact"]')).toBeNull();
  });

  it("names the page its link opens: Model tiers for a missing tier, Providers for a refused sign-in", () => {
    const link = (host: HTMLElement, name: string) => host.querySelector<HTMLAnchorElement>(`a[data-link="${name}"]`);
    const tiers = link(mount(failed("no-tier-mapped")), "tiers");
    expect(tiers?.textContent).toBe("Settings › Agents & models › Model tiers");
    expect(tiers?.getAttribute("href")).toContain("agents/model-tiers");
    dispose?.();
    const providers = link(mount(failed("authentication")), "providers");
    expect(providers?.textContent).toBe("Settings › Agents & models › Providers");
    expect(providers?.getAttribute("href")).toContain("agents/providers");
  });

  it("leads with Stop and compact for a conversation too long, which stops first", async () => {
    answerCard.mockClear();
    const host = mount(failed("context-full"));
    expect(host.textContent).toContain("The conversation is too long for the model");
    expect(host.querySelector("[data-compact-hint]")?.textContent).toContain("send your message again");
    const compact = host.querySelector<HTMLButtonElement>('[data-action="stop-and-compact"]');
    expect(compact?.dataset.tone).toBe("primary");
    expect(host.querySelector<HTMLButtonElement>('[data-action="switch-model"]')?.dataset.tone).not.toBe("primary");
    compact?.click();
    await vi.waitFor(() => { expect(answerCard).toHaveBeenCalledWith("k1", { kind: "turn-failed", choice: "stop" }); });
    expect(stopAndCompact).toHaveBeenCalledWith("c1", expect.any(Function));
  });
});
