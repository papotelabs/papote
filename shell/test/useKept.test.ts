// @vitest-environment jsdom
// `keep` in the shell's library (ui/lib/useKept.ts, keptScroll.ts) and where a plugin view keeps
// (ui/plugins/keptScope.ts): a plain signal with no name, kept under scope + name + part with one,
// following the name, nothing of a secret conversation; the scroll place tried until reached.

import { createComponent, createSignal, type Accessor } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { keptRead } from "../src/state/kept";
import { markSecret } from "../src/state/secretConversation";
import { KeptScopeContext, keptPlace, useKept, type KeptElementScope } from "../src/ui/lib/useKept";
import { SCROLL_RESTORE_MS, readOffsets, restoreScroll, scrollTowards, type ScrollBox } from "../src/ui/lib/keptScroll";
import { conversationOfScope, viewKeptScope } from "../src/ui/plugins/keptScope";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
});

/** `useKept(keep, "size", 10, …)` in a component under `scope`: its getter and setter. */
function mount(scope: KeptElementScope | null, keep: Accessor<string | undefined>, options: { continuous?: boolean } = {}) {
  let api: [Accessor<number>, (v: number) => void] | undefined;
  const Probe = () => {
    api = useKept(keep, "size", 10, keptRead.number(0, 100), options);
    return null;
  };
  dispose = render(() => createComponent(KeptScopeContext.Provider, {
    value: () => scope,
    get children() { return createComponent(Probe, {}); },
  }), document.body);
  if (!api) throw new Error("not mounted");
  return api;
}

const keys = () => Object.keys(localStorage).filter((k) => k.startsWith("papote.")).sort();

describe("useKept", () => {
  it("is a plain signal with no name, or one that is no keep name: nothing stored", () => {
    for (const name of [undefined, "", "a\nb"]) {
      const [get, set] = mount(null, () => name);
      set(40);
      expect(get()).toBe(40);
      dispose?.();
    }
    expect(keys()).toEqual([]);
  });

  it("keeps under the name alone on this machine with no scope, and the default removes it", () => {
    const [get, set] = mount(null, () => "activity.split");
    set(40);
    expect(keys()).toEqual(["papote.ui.element:activity.split#size"]);
    dispose?.();
    const [again, setAgain] = mount(null, () => "activity.split");
    expect(again()).toBe(40);
    setAgain(10);
    expect(get()).toBe(10);
    expect(keys()).toEqual([]);
  });

  it("keeps under the scope given, and follows the name", () => {
    const [name, setName] = createSignal("scroll:a.md");
    const [get, set] = mount({ scope: "workspace", id: "dev/files/shell.tab:files" }, name);
    set(30);
    setName("scroll:b.md");
    expect(get()).toBe(10);
    set(50);
    setName("scroll:a.md");
    expect(get()).toBe(30);
    expect(keys()).toEqual([
      "papote.ui.element.ws:dev/files/shell.tab:files/scroll:a.md#size",
      "papote.ui.element.ws:dev/files/shell.tab:files/scroll:b.md#size",
    ]);
  });

  it("writes a continuous value after the debounce", () => {
    vi.useFakeTimers();
    const [, set] = mount(null, () => "zoom", { continuous: true });
    set(20);
    set(25);
    expect(keys()).toEqual([]);
    vi.advanceTimersByTime(300);
    expect(localStorage.getItem("papote.ui.element:zoom#size")).toContain('"v":25');
  });

  it("keeps nothing of a secret conversation's card, and answers the default for what storage holds wrong", () => {
    markSecret("c_secret");
    const [get, set] = mount(viewKeptScope({ workspace: "dev", plugin: "git", view: "conversation.card:pr" }, "c_secret"), () => "split");
    set(33);
    expect(get()).toBe(33);
    expect(keys()).toEqual([]);
    dispose?.();
    localStorage.setItem("papote.ui.element:bad#size", '{"t":1,"v":"wide"}');
    expect(mount(null, () => "bad")[0]()).toBe(10);
  });
});

describe("where a view keeps", () => {
  it("per workspace, per conversation for a card or a view lent into one, per machine outside a workspace", () => {
    const owner = { workspace: "dev", plugin: "git", view: "shell.tab:git" };
    expect(viewKeptScope(owner, null)).toEqual({ scope: "workspace", id: "dev/git/shell.tab:git" });
    expect(viewKeptScope(owner, "c_1")).toEqual({ scope: "conversation", id: "c_1/git/shell.tab:git" });
    expect(viewKeptScope({ ...owner, workspace: "" }, null)).toEqual({ scope: "window", id: "view/git/shell.tab:git" });
    expect(conversationOfScope({ scope: "conversation", id: "c_1/git/x" })).toBe("c_1");
    expect(conversationOfScope({ scope: "workspace", id: "dev/git/x" })).toBeNull();
    expect(conversationOfScope(null)).toBeNull();
    expect(keptPlace({ scope: "workspace", id: "dev/p/v" }, "a", "share")?.id).toBe("dev/p/v/a#share");
    expect(keptPlace(null, 4, "share")).toBeNull();
  });
});

describe("the scroll place", () => {
  /** A box whose content the test grows. */
  const box = (height: number): ScrollBox & { grow: (h: number) => void } => {
    let content = height;
    return {
      scrollTop: 0, scrollLeft: 0, clientHeight: 100, clientWidth: 100, scrollWidth: 100,
      get scrollHeight() { return content; },
      grow(h) { content = h; },
    };
  };

  it("reads back two offsets, anything else none", () => {
    expect(readOffsets({ top: 3, left: 0 })).toEqual({ top: 3, left: 0 });
    for (const bad of [null, 3, { top: -1, left: 0 }, { top: 1 }, { top: Infinity, left: 0 }]) expect(readOffsets(bad)).toBeUndefined();
  });

  it("goes as far as the content allows, and says when it is there", () => {
    const b = box(150);
    expect(scrollTowards(b, { top: 200, left: 0 })).toBe(false);
    expect(b.scrollTop).toBe(50);
    b.grow(400);
    expect(scrollTowards(b, { top: 200, left: 0 })).toBe(true);
    expect(b.scrollTop).toBe(200);
  });

  it("tries again as the content grows, until reached", () => {
    const b = box(100);
    let retry = (): void => undefined;
    const unwatch = vi.fn();
    const restore = restoreScroll(b, { top: 300, left: 0 }, { watch: (fn) => { retry = fn; return unwatch; }, later: () => () => undefined });
    expect(restore.active()).toBe(true);
    b.grow(250);
    retry();
    expect(b.scrollTop).toBe(150);
    b.grow(500);
    retry();
    expect(b.scrollTop).toBe(300);
    expect(restore.active()).toBe(false);
    expect(unwatch).toHaveBeenCalledOnce();
  });

  it("gives up when the person scrolls, or after SCROLL_RESTORE_MS", () => {
    vi.useFakeTimers();
    const later = (fn: () => void, ms: number) => { const t = setTimeout(fn, ms); return () => { clearTimeout(t); }; };
    const stopped = restoreScroll(box(100), { top: 300, left: 0 }, { watch: () => () => undefined, later });
    stopped.stop();
    expect(stopped.active()).toBe(false);
    const timed = restoreScroll(box(100), { top: 300, left: 0 }, { watch: () => () => undefined, later });
    vi.advanceTimersByTime(SCROLL_RESTORE_MS - 1);
    expect(timed.active()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(timed.active()).toBe(false);
    // Reached at once: nothing is watched.
    const watch = vi.fn(() => () => undefined);
    expect(restoreScroll(box(500), { top: 300, left: 0 }, { watch, later }).active()).toBe(false);
    expect(watch).not.toHaveBeenCalled();
  });
});
