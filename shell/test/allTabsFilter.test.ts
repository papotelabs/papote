// @vitest-environment jsdom
// The All tabs list's filter (ui/frame/AllTabs.tsx): where it stands and the focus it takes, the
// rows it keeps (hidden ones too), its keys (↓, ↑ back, Enter, Escape twice, Space typed), the
// no-match line, moves off while it filters, and an empty filter at each opening and for another
// workspace; none while there is no tab to list.

import type { PluginTab } from "../src/state/plugins";
import type { TopicState } from "../src/api/topics";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { navigate } from "../src/state/router";
import { AllTabs } from "../src/ui/frame/AllTabs";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof Element.prototype.scrollIntoView !== "function") {
    Element.prototype.scrollIntoView = function scrollIntoView(this: Element) { /* jsdom lays nothing out */ };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  navigate("/");
});

const tab = (segment: string, title: string) =>
  ({ segment, plugin: { id: segment, name: title }, tab: { title, icon: "file" } }) as unknown as PluginTab;
const TABS = [tab("files", "Files"), tab("git", "Git"), tab("wiki", "Wiki"), tab("gitlab", "GitLab")];

const key = (target: EventTarget, init: KeyboardEventInit) => {
  const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(e);
  return e;
};

function mount(over: { tabs?: readonly PluginTab[]; status?: TopicState<unknown>["status"]; error?: string | null } = {}) {
  const onHide = vi.fn();
  const onMove = vi.fn();
  const [slug, setSlug] = createSignal("dev");
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(AllTabs, {
    get slug() { return slug(); },
    tabs: over.tabs ?? TABS,
    hidden: new Set(["gitlab"]),
    current: null,
    hiddenCurrent: null,
    status: over.status ?? "ready",
    error: over.error ?? null,
    anchorRef: () => undefined,
    onHide,
    onMove,
    onReset: () => undefined,
  }), host);
  const button = host.querySelector<HTMLButtonElement>("[data-action=all-tabs]") as HTMLButtonElement;
  const pop = () => document.querySelector<HTMLElement>("#all-tabs-pop");
  const field = () => document.querySelector<HTMLInputElement>("[data-field=all-tabs-filter]");
  const rows = () => [...document.querySelectorAll<HTMLElement>('[role="option"]')];
  const shown = () => rows().map((r) => r.querySelector<HTMLElement>("[data-tab]")?.dataset.tab);
  const list = () => document.querySelector<HTMLElement>('[data-part="all-tabs-list"]');
  const type = (text: string) => {
    const f = field() as HTMLInputElement;
    f.value = text;
    f.dispatchEvent(new InputEvent("input", { bubbles: true }));
  };
  return { onHide, onMove, setSlug, button, pop, field, rows, shown, list, type };
}

describe("the All tabs list's filter", () => {
  it("stands under the title, above the rows, and takes the focus as the list opens", async () => {
    const t = mount();
    t.button.click();
    const f = t.field() as HTMLInputElement;
    const box = document.querySelector('[data-part="all-tabs-box"]') as HTMLElement;
    const title = box.querySelector("p") as HTMLElement;
    const list = t.list() as HTMLElement;
    expect(title.compareDocumentPosition(f) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(f.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // It keeps its height while the rows scroll in the room left.
    expect(f.closest(".ui-text-field-box")?.classList.contains("flex-none")).toBe(true);
    expect(f.getAttribute("aria-label")).toBe("Find a tab");
    await vi.waitFor(() => { expect(document.activeElement).toBe(f); });
  });

  it("keeps the rows whose title holds its text, case and spaces aside, hidden ones dimmed", () => {
    const t = mount();
    t.button.click();
    t.type("  GIT ");
    expect(t.shown()).toEqual(["git", "gitlab"]);
    const hidden = t.rows()[1] as HTMLElement;
    expect(hidden.querySelector("[data-off]")).not.toBeNull();
    expect(hidden.textContent).toContain("Hidden");
    expect(hidden.querySelector("[data-action=show-tab]")).not.toBeNull();
    // Hiding or showing a row found works.
    (hidden.querySelector("[data-action=show-tab]") as HTMLElement).click();
    expect(t.onHide).toHaveBeenLastCalledWith("gitlab", false);
    key(t.rows()[0] as HTMLElement, { key: " ", code: "Space" });
    expect(t.onHide).toHaveBeenLastCalledWith("git", true);
    t.type("");
    expect(t.shown()).toEqual(["files", "git", "wiki", "gitlab"]);
  });

  it("says so, as a status, when no row is found", () => {
    const t = mount();
    t.button.click();
    t.type("zed ");
    expect(t.rows()).toHaveLength(0);
    const none = document.querySelector('[data-part="all-tabs-no-match"]');
    expect(none?.getAttribute("role")).toBe("status");
    expect(none?.textContent).toBe("No tab matches “zed”.");
    // Enter finds nothing to open: the list stays.
    expect(key(t.field() as HTMLElement, { key: "Enter" }).defaultPrevented).toBe(true);
    expect(t.pop()).not.toBeNull();
  });

  it("goes to the rows on ↓ and back on ↑ from the first; Enter opens the first row found", () => {
    const t = mount();
    t.button.click();
    const f = t.field() as HTMLInputElement;
    f.focus();
    // No filter: Enter opens nothing, ↑ in the field is the field's.
    expect(key(f, { key: "Enter" }).defaultPrevented).toBe(false);
    expect(t.pop()).not.toBeNull();
    expect(key(f, { key: "ArrowDown" }).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(t.rows()[0]);
    key(t.rows()[0] as HTMLElement, { key: "ArrowDown" });
    expect(document.activeElement).toBe(t.rows()[1]);
    expect(key(t.rows()[1] as HTMLElement, { key: "ArrowUp" }).defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(t.rows()[0]);
    key(t.rows()[0] as HTMLElement, { key: "ArrowUp" });
    expect(document.activeElement).toBe(f);
    t.type("wi");
    expect(key(f, { key: "Enter" }).defaultPrevented).toBe(true);
    expect(t.pop()).toBeNull();
    expect(window.location.pathname).toBe("/w/dev/wiki");
  });

  it("types a space rather than toggling a tab, and empties on Escape before the list closes", () => {
    const t = mount();
    t.button.click();
    const f = t.field() as HTMLInputElement;
    f.focus();
    expect(key(f, { key: " ", code: "Space" }).defaultPrevented).toBe(false);
    expect(t.onHide).not.toHaveBeenCalled();
    t.type("git");
    expect(f.getAttribute("data-own-escape")).toBe("true");
    expect(key(f, { key: "Escape" }).defaultPrevented).toBe(true);
    expect(f.value).toBe("");
    expect(t.rows()).toHaveLength(4);
    expect(t.pop()).not.toBeNull();
    key(f, { key: "Escape" });
    expect(t.pop()).toBeNull();
  });

  it("turns moves off while it filters, and their keys' hint with them", () => {
    const t = mount();
    t.button.click();
    const described = () => (t.list()?.getAttribute("aria-describedby") ?? "").split(" ").filter((s) => s !== "");
    expect(described()).toHaveLength(2);
    expect(t.list()?.hasAttribute("aria-keyshortcuts")).toBe(true);
    key(t.rows()[0] as HTMLElement, { key: "ArrowDown", altKey: true });
    expect(t.onMove).toHaveBeenCalledTimes(1);
    t.type("i");
    expect(t.shown()).toEqual(["files", "git", "wiki", "gitlab"]);
    expect(described()).toHaveLength(1);
    expect(document.getElementById(described()[0] ?? "")?.textContent).toBe("Space shows or hides the tab.");
    expect(t.list()?.hasAttribute("aria-keyshortcuts")).toBe(false);
    key(t.rows()[0] as HTMLElement, { key: "ArrowDown", altKey: true });
    expect(t.onMove).toHaveBeenCalledTimes(1);
  });

  it("is empty each time the list opens, and for another workspace", () => {
    const t = mount();
    t.button.click();
    t.type("git");
    t.button.click();
    expect(t.pop()).toBeNull();
    t.button.click();
    expect(t.field()?.value).toBe("");
    expect(t.rows()).toHaveLength(4);
    t.type("git");
    t.setSlug("other");
    expect(t.field()?.value).toBe("");
    expect(t.rows()).toHaveLength(4);
  });

  it("is not drawn while there is no tab to list", () => {
    for (const over of [{ tabs: [], status: "loading" as const }, { tabs: [], status: "error" as const, error: "down" }, { tabs: [] }]) {
      const t = mount(over);
      t.button.click();
      expect(t.pop()).not.toBeNull();
      expect(t.field()).toBeNull();
      dispose?.();
      dispose = undefined;
      document.body.innerHTML = "";
    }
  });
});
