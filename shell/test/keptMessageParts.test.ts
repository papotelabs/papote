// @vitest-environment jsdom
// What the conversations panel keeps through the library's `keep` (ui/lib/useKept.ts): a message's
// diagram zoom under its conversation (MessageMarkdown.tsx), never for a secret conversation nor
// one whose status is not known yet, and gone with the conversation; the list's scroll kept in its workspace
// (Dock.tsx gives SelectList a name and the workspace's scope), gone with the workspace.

import { createComponent, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { forgetKeptWorkspace, pruneKeptConversations } from "../src/state/kept";
import { markSecret, setSecretLookup } from "../src/state/secretConversation";
import { MessageMarkdown, messageKeptScope } from "../src/ui/dock/MessageMarkdown";
import { SelectList } from "../src/ui/lib";
import type { KeptAt } from "../src/ui/lib/markdownKept";
import { KeptScopeContext } from "../src/ui/lib/useKept";
import { keptKeys, scrollBy, stubLayout } from "./keptLayout";

// A plugin's diagram, as the fence table would draw it: it keeps a zoom under the place it is given.
vi.mock("../src/ui/lib/diagrams/fenceDiagrams", async () => {
  const solid = await import("solid-js");
  const { useKept } = await import("../src/ui/lib/useKept");
  const Picture = (p: { kept?: KeptAt }) => {
    const [zoom, setZoom] = useKept<number>(() => p.kept?.keep, `${p.kept?.at ?? ""}zoom`, 1, (v) => (typeof v === "number" ? v : undefined));
    const el = document.createElement("button");
    el.dataset.testDiagram = "";
    el.dataset.kept = p.kept === undefined ? "" : `${p.kept.keep}|${p.kept.at}`;
    solid.createRenderEffect(() => { el.dataset.zoom = String(zoom()); });
    el.addEventListener("click", () => { setZoom(2); });
    return el;
  };
  const draw = { langs: new Set(["mermaid"]), draw: (_lang: string, _source: string, kept?: KeptAt) => solid.createComponent(Picture, { kept }) };
  return { useFenceDiagrams: () => () => draw };
});

let dispose: (() => void) | undefined;
beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setSecretLookup(() => undefined);
  vi.useRealTimers();
});

function draw(part: () => JSX.Element): HTMLElement {
  dispose?.();
  document.body.innerHTML = "";
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(part, host);
  return host;
}

/** Whether `needle` is in any key or value of either storage (asserted as a boolean, never printed). */
function stored(needle: string): boolean {
  window.dispatchEvent(new Event("pagehide"));
  for (const s of [localStorage, sessionStorage]) {
    for (let i = 0; i < s.length; i++) {
      const key = s.key(i) ?? "";
      if (key.includes(needle) || (s.getItem(key) ?? "").includes(needle)) return true;
    }
  }
  return false;
}
const TEXT = "Intro.\n\n```mermaid\ngraph TD; a-->b\n```";

/**
 * Draws a settled message of `conversation`; its diagram (the mock above) keeps a zoom as a drawn
 * picture does, and answers whether it was told where to keep it.
 */
async function zoomIn(conversation: string): Promise<boolean> {
  const host = draw(() => createComponent(MessageMarkdown, { text: TEXT, conversation, keep: "msg:m_marker.0" }));
  await vi.waitFor(() => { expect(host.querySelector("[data-test-diagram]")).not.toBeNull(); });
  const el = host.querySelector<HTMLElement>("[data-test-diagram]");
  el?.click();
  return el?.dataset.kept === "msg:m_marker.0|pre0.";
}

describe("a message's diagram", () => {
  it("keeps its zoom under a conversation known not secret, finds it again, and it goes with the conversation", async () => {
    setSecretLookup((id) => (id === "c_open" ? false : undefined));
    expect(await zoomIn("c_open")).toBe(true);
    expect(stored("m_marker")).toBe(true);
    const host = draw(() => createComponent(MessageMarkdown, { text: TEXT, conversation: "c_open", keep: "msg:m_marker.0" }));
    await vi.waitFor(() => { expect(host.querySelector<HTMLElement>("[data-test-diagram]")?.dataset.zoom).toBe("2"); });
    pruneKeptConversations(() => false);
    expect([stored("m_marker"), stored("c_open")]).toEqual([false, false]);
  });

  it("leaves nothing in storage for a secret conversation, nor one whose status is not known", async () => {
    markSecret("c_hidden");
    expect(await zoomIn("c_hidden")).toBe(false);
    expect(await zoomIn("c_unknown")).toBe(false);
    expect([stored("m_marker"), stored("c_hidden"), stored("c_unknown")]).toEqual([false, false, false]);
    expect([messageKeptScope("c_hidden"), messageKeptScope("c_unknown"), messageKeptScope(undefined)]).toEqual([null, null, null]);
  });
});

describe("the conversations list's scroll", () => {
  it("is kept in its workspace and goes with it", () => {
    vi.useFakeTimers();
    const unstub = stubLayout();
    try {
      const list = (slug: string) => () => (
        createComponent(KeptScopeContext.Provider, {
          value: () => ({ scope: "workspace" as const, id: slug }),
          get children() {
            return createComponent(SelectList<string>, { label: "rows", items: ["a", "b"], itemKey: (s) => s, keep: `dock.list:${slug}`, children: (s) => s });
          },
        })
      );
      const host = draw(list("dev"));
      const box = host.querySelector<HTMLElement>("[role=listbox]");
      if (box === null) throw new Error("no list");
      scrollBy(box, 240);
      vi.advanceTimersByTime(400);
      expect(stored("dock.list:dev#scroll")).toBe(true);
      forgetKeptWorkspace("dev");
      expect(stored("dock.list:dev")).toBe(false);
      expect(keptKeys()).toEqual([]);
    } finally {
      unstub();
    }
  });
});
