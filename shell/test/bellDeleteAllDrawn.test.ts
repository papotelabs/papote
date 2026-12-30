// @vitest-environment jsdom
// The bell's Delete all (ui/frame/Bell.tsx): at the foot's left, away from Mark all read; it
// follows the workspace picker (never the chips), says which workspace it clears, is greyed with
// nothing to delete there (older entries not loaded count), keeps the focus once pressed, and is in
// the head's right-click menu too.

import type { NotificationParams } from "@bindings/NotificationParams";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ClearScope } from "../src/state/bellScope";

const fake = vi.hoisted(() => ({
  set: null as null | ((over: { entries?: NotificationParams[]; more?: boolean; clearing?: boolean }) => void),
  deleted: [] as ClearScope[],
}));
vi.mock("../src/state/notifications", async (importOriginal) => {
  const { createStore } = await import("solid-js/store");
  const { createSignal } = await import("solid-js");
  const [state, setState] = createStore({ status: "ready", error: null, unread: 0, needsYou: 0, more: false, loadingMore: false, clearing: false, entries: [] as NotificationParams[] });
  fake.set = (over) => { setState(over); };
  const [open, setOpen] = createSignal(true);
  return {
    ...(await importOriginal<object>()),
    bell: { state, markAllRead: () => Promise.resolve() },
    bellOpen: open,
    setBellOpen: setOpen,
    dndUntilNow: () => null,
    // As the bell: the scope's entries out at once, a clearing on its way.
    deleteAll: (scope: ClearScope) => {
      fake.deleted.push(scope);
      setState({ clearing: true, entries: state.entries.filter((e) => (scope.kind === "all" ? false : scope.kind === "outside" ? e.workspace !== undefined : e.workspace !== scope.workspace)) });
    },
  };
});
vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  workspaces: { list: [{ slug: "dev", name: "Dev", plugins: [] }, { slug: "mkt", name: "Marketing", plugins: [] }] },
}));
// The list stands in for BellList: its picker's choices as buttons.
vi.mock("../src/ui/frame/BellList", () => ({
  BellList: (props: { onWorkspace: (w: string) => void }) =>
    ["*", "mkt", "dev", ""].map((w) => {
      const b = document.createElement("button");
      b.dataset.pick = w;
      b.addEventListener("click", () => { props.onWorkspace(w); });
      return b;
    }),
}));

import { isSubmenu, providerOf, SEPARATOR, type MenuAction } from "../src/ui/lib/contextMenu";
import { Bell } from "../src/ui/frame/Bell";

const entry = (id: string, over: Partial<NotificationParams> = {}): NotificationParams => ({ id, kind: "notice", title: id, at: 0, read: true, workspace: "dev", ...over });

let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fake.deleted.length = 0;
  fake.set?.({ entries: [], more: false, clearing: false });
});

function draw() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Bell, { workspace: null }), host);
  const button = () => {
    const b = host.querySelector<HTMLButtonElement>("[data-action='bell-delete-all']");
    if (!b) throw new Error("no Delete all");
    return b;
  };
  const pick = (w: string) => { host.querySelector<HTMLButtonElement>(`[data-pick='${w}']`)?.click(); };
  const off = () => button().disabled || button().getAttribute("aria-disabled") === "true";
  const menuItem = () => {
    const head = host.querySelector("h3")?.parentElement;
    if (!head) throw new Error("no head");
    const items = providerOf(head)?.({ target: head, via: "mouse", at: { x: 0, y: 0 }, selection: "" }) ?? [];
    const found = items.find((e): e is MenuAction => e !== SEPARATOR && !isSubmenu(e) && e.id === "bell-delete-all");
    if (!found) throw new Error("no Delete all in the head's menu");
    return found;
  };
  return { host, button, pick, off, menuItem };
}

describe("Delete all", () => {
  it("sits at the foot's left, before the settings link, with a trash icon", () => {
    fake.set?.({ entries: [entry("n_1")] });
    const { button } = draw();
    const foot = button().parentElement;
    expect(foot?.firstElementChild).toBe(button());
    expect(foot?.querySelector("[data-action='bell-settings']")).not.toBeNull();
    expect(button().textContent).toBe("Delete all");
    expect(button().querySelector(".ui-icon, svg")).not.toBeNull();
  });

  it("is greyed with nothing to delete in the workspace picked, older entries not loaded counting", () => {
    const { button, pick, off, menuItem } = draw();
    expect(off()).toBe(true);
    expect(menuItem().disabled).toBe(true);
    fake.set?.({ entries: [entry("n_2"), entry("n_1", { workspace: "mkt" })] });
    expect(off()).toBe(false);
    pick("");
    expect(off()).toBe(true);
    expect(button().title).toBe("Delete every notification outside any workspace");
    fake.set?.({ more: true });
    expect(off()).toBe(false);
    expect(menuItem().disabled).toBe(false);
  });

  it("follows the workspace picker, says which it clears, and keeps the focus once pressed", () => {
    fake.set?.({ entries: [entry("n_3"), entry("n_2", { workspace: "mkt" }), entry("n_1", { workspace: undefined })] });
    const { button, pick, off } = draw();
    expect(button().title).toBe("Delete every notification, of every workspace");
    pick("mkt");
    expect(button().title).toBe("Delete every notification of Marketing");
    button().focus();
    button().click();
    expect(fake.deleted).toEqual([{ kind: "workspace", workspace: "mkt" }]);
    // Greyed while it runs, and the focus stays on it.
    expect(off()).toBe(true);
    expect(document.activeElement).toBe(button());
    // A second press does nothing.
    button().click();
    expect(fake.deleted).toHaveLength(1);
  });

  it("takes only the entries outside any workspace there, and everything under All workspaces, from the head's menu too", () => {
    fake.set?.({ entries: [entry("n_2"), entry("n_1", { workspace: undefined })] });
    const { pick, menuItem } = draw();
    pick("");
    menuItem().run();
    expect(fake.deleted).toEqual([{ kind: "outside" }]);
    fake.set?.({ clearing: false });
    pick("*");
    menuItem().run();
    expect(fake.deleted).toEqual([{ kind: "outside" }, { kind: "all" }]);
  });
});
