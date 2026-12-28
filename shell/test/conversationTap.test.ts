// @vitest-environment jsdom
// A tap on a conversation row opens it (ui/dock/Dock.tsx, `activateOn="click"` on SelectList, since
// #272): a phone has no double-click (a double tap zooms) and no Enter, so a tap that only
// selected, as before, left the row shut. A touch's click is a PointerEvent whose `pointerType` is "touch"; jsdom has no
// PointerEvent, so the events here are mouse events carrying that field. The mouse keeps its
// modifiers: Ctrl or Shift + click selects without opening.

import type { Conversation } from "@bindings/Conversation";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it } from "vitest";

const { ConversationList } = await import("../src/ui/dock/Dock");

/** A conversation whose id is `c_<id>`, an id the address takes (`?c=`). */
const make = (id: string): Conversation => ({
  id: `c_${id}`, workspace: "w", title: `T-${id}`, tags: [], state: "your-turn", agent: "assistant", provider: "demo", model: "demo",
  effort: null, approvalMode: "ask", modelChosen: false, effortChosen: false, costMicros: 0, messageCount: 1, createdAt: 0, updatedAt: 0,
}) as unknown as Conversation;

let dispose: (() => void) | undefined;
beforeAll(() => {
  Object.defineProperty(Element.prototype, "scrollIntoView", { configurable: true, value: () => undefined });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  window.history.replaceState(null, "", "/");
});

function mount() {
  window.history.replaceState(null, "", "/w/w");
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ConversationList, {
    list: { status: "ready", error: null, groups: [{ slug: "w", name: "W", rows: [make("a"), make("b"), make("c")] }] },
    frame: "w",
    label: "Conversations",
    workspaceName: "W",
    onNew: () => undefined,
  }), host);
  const row = (id: string) => {
    const el = host.querySelector<HTMLElement>(`[role=row][data-key="c_${id}"]`);
    if (!el) throw new Error(`no row ${id}`);
    return el;
  };
  return { row };
}

/** The event a pointer of `pointerType` sends, as jsdom can make it. */
function pointer(type: string, pointerType: "touch" | "mouse", init: MouseEventInit = {}): MouseEvent {
  const e = new MouseEvent(type, { bubbles: true, cancelable: true, button: 0, detail: 1, ...init });
  Object.defineProperty(e, "pointerType", { value: pointerType });
  Object.defineProperty(e, "pointerId", { value: 1 });
  return e;
}

/** A finger's tap: down, up, then the click it makes. */
function tap(el: HTMLElement) {
  el.dispatchEvent(pointer("pointerdown", "touch"));
  el.dispatchEvent(pointer("pointerup", "touch"));
  el.dispatchEvent(pointer("click", "touch"));
}

const openId = () => new URLSearchParams(window.location.search).get("c");

describe("a tap on a conversation row", () => {
  it("opens the conversation, the row selected and current", () => {
    const { row } = mount();
    tap(row("b"));
    expect(openId()).toBe("c_b");
    expect(row("b").getAttribute("aria-selected")).toBe("true");
    expect(row("b").getAttribute("aria-current")).toBe("true");
  });

  it("opens another one on the next tap, as a phone's list does", () => {
    const { row } = mount();
    tap(row("a"));
    tap(row("c"));
    expect(openId()).toBe("c_c");
    expect(row("a").getAttribute("aria-selected")).toBe("false");
    expect(row("a").getAttribute("aria-current")).toBeNull();
  });

  it("leaves a mouse's Ctrl and Shift clicks selecting, not opening", () => {
    const { row } = mount();
    row("a").dispatchEvent(pointer("click", "mouse", { ctrlKey: true }));
    row("c").dispatchEvent(pointer("click", "mouse", { shiftKey: true }));
    expect(openId()).toBeNull();
    expect(["a", "b", "c"].map((id) => row(id).getAttribute("aria-selected"))).toEqual(["true", "true", "true"]);
  });
});
