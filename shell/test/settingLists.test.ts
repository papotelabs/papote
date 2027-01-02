// @vitest-environment jsdom
// The list and path editors of a plugin's settings page (ui/settings/SettingLists.tsx), drawn: a
// list of text or globs (add, remove, a repeated entry flashes instead of being added twice), a
// path setting kept relative to the workspace folder, a list of paths, and a folder of this computer.

import type { FsStatResult } from "@bindings/FsStatResult";
import { createComponent, createSignal, type JSX } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});

import type { FileBrowser } from "../src/ui/lib";
import { OUTSIDE_WORKSPACE } from "../src/state/pluginSettings";
import { st } from "../src/ui/settings/pluginSettingsStrings";
import { PathList, SettingFolder, SettingPath, StringList } from "../src/ui/settings/SettingLists";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
});

function mount(draw: () => JSX.Element): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw, host);
  return host;
}
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
function q<T extends HTMLElement = HTMLElement>(host: ParentNode, sel: string): T {
  const el = host.querySelector(sel);
  if (!(el instanceof HTMLElement)) throw new Error(`missing ${sel}`);
  return el as T;
}
function type(el: HTMLInputElement, value: string): void {
  el.value = value;
  el.dispatchEvent(new InputEvent("input", { bubbles: true }));
}
const leave = (el: HTMLElement) => { el.dispatchEvent(new FocusEvent("blur")); };
const entries = (host: ParentNode) => [...host.querySelectorAll("[data-entry]")].map((e) => e.getAttribute("data-entry"));

/** A browser whose `stat` answers from a table of paths. */
function browserOf(known: Record<string, Partial<FsStatResult>>): FileBrowser & { stat: ReturnType<typeof vi.fn> } {
  const stat = vi.fn((path: string): Promise<FsStatResult> => {
    const hit = known[path];
    return hit === undefined ? Promise.reject(new Error(`missing ${path}`)) : Promise.resolve({ path, kind: "file", access: "write", ...hit });
  });
  return { scoped: true, list: () => Promise.reject(new Error("not listed")), stat };
}

/** A list under test, its items kept as the page keeps them: in a signal the list edits. */
function listed(items: string[], draw: (get: () => string[], set: (v: string[]) => void) => JSX.Element): { host: HTMLElement; items: () => string[] } {
  const [get, set] = createSignal(items);
  return { host: mount(() => draw(get, set)), items: get };
}

describe("a list of text", () => {
  const draw = (get: () => string[], set: (v: string[]) => void, extra: { glob?: boolean; disabled?: boolean; folder?: string | null } = {}) =>
    createComponent(StringList, {
      setting: "tags", title: "Tags", get items() { return get(); }, glob: extra.glob ?? false, disabled: extra.disabled ?? false,
      browse: extra.folder === undefined ? undefined : { browser: browserOf({}), folder: extra.folder }, onChange: set,
    });

  it("says it is empty when it has no entry", () => {
    const { host } = listed([], draw);
    expect(host.textContent).toContain(st("list.empty"));
    expect(host.querySelector("ul")).toBeNull();
  });

  it("adds a typed entry with the button, trimmed, and empties the field", () => {
    const { host, items } = listed(["a"], draw);
    expect(q<HTMLButtonElement>(host, '[data-action="add-entry"]').disabled).toBe(true);
    const field = q<HTMLInputElement>(host, '[data-part="add-entry"]');
    type(field, "  b  ");
    q(host, '[data-action="add-entry"]').click();
    expect(items()).toEqual(["a", "b"]);
    expect(field.value).toBe("");
  });

  it("adds a typed entry with Enter without submitting the form around it", () => {
    const { host, items } = listed([], draw);
    const field = q<HTMLInputElement>(host, '[data-part="add-entry"]');
    type(field, "x");
    const enter = new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true });
    field.dispatchEvent(enter);
    expect(enter.defaultPrevented).toBe(true);
    expect(items()).toEqual(["x"]);
  });

  it("does not add an entry twice: it says it is there and marks it", () => {
    const { host, items } = listed(["a", "b"], draw);
    type(q<HTMLInputElement>(host, '[data-part="add-entry"]'), "b");
    q(host, '[data-action="add-entry"]').click();
    expect(items()).toEqual(["a", "b"]);
    expect(host.querySelector("output")?.textContent).toBe(st("list.already", { entry: "b" }));
    expect(q(host, '[data-entry="b"]').hasAttribute("data-flash")).toBe(true);
    expect(q(host, '[data-entry="a"]').hasAttribute("data-flash")).toBe(false);
  });

  it("removes an entry and forgets the note", () => {
    const { host, items } = listed(["a", "b"], draw);
    q(host, '[data-entry="a"] [data-action="remove-entry"]').click();
    expect(items()).toEqual(["b"]);
  });

  it("takes nothing when it is off", () => {
    const { host } = listed(["a"], (g, s) => draw(g, s, { disabled: true }));
    expect(q<HTMLInputElement>(host, '[data-part="add-entry"]').disabled).toBe(true);
    expect(q<HTMLButtonElement>(host, '[data-action="remove-entry"]').disabled).toBe(true);
  });

  it("explains globs for a glob list only", () => {
    expect(listed([], (g, s) => draw(g, s, { glob: true })).host.textContent).toContain(st("list.glob"));
    dispose?.();
    expect(listed([], draw).host.textContent).not.toContain(st("list.glob"));
  });

  it("offers Browseâ€¦ only with a browser, and off when the workspace has no folder", () => {
    expect(listed([], draw).host.querySelector('[data-action="browse"]')).toBeNull();
    dispose?.();
    const off = listed([], (g, s) => draw(g, s, { glob: true, folder: null })).host;
    expect(q<HTMLButtonElement>(off, '[data-action="browse"]').disabled).toBe(true);
    expect(q(off, '[data-action="browse"]').getAttribute("title")).toBe(st("list.noFolder"));
    dispose?.();
    const on = listed([], (g, s) => draw(g, s, { glob: true, folder: "/work/docs" })).host;
    expect(q<HTMLButtonElement>(on, '[data-action="browse"]').disabled).toBe(false);
  });
});

describe("a path setting", () => {
  const draw = (browser: FileBrowser, folder: string | null, onChange: (v: string) => void, value = "") =>
    createComponent(SettingPath, {
      setting: "log", label: "Log file", value, mode: "file", extensions: [], disabled: false, browse: { browser, folder }, onChange,
    });

  it("keeps a typed path relative to the workspace folder once it checks out", async () => {
    const browser = browserOf({ "/work/docs/logs/a.txt": {} });
    const onChange = vi.fn<(v: string) => void>();
    const host = mount(() => draw(browser, "/work/docs", onChange));
    const field = q<HTMLInputElement>(host, '[data-setting-field="log"]');
    type(field, "logs/a.txt");
    leave(field);
    await vi.waitFor(() => { expect(onChange).toHaveBeenCalledWith("logs/a.txt"); });
    // eslint-disable-next-line @typescript-eslint/unbound-method -- a mock
    expect(browser.stat).toHaveBeenCalledWith("/work/docs/logs/a.txt");
  });

  it("refuses a path outside the workspace folder, under the field", async () => {
    const browser = browserOf({ "/etc/passwd": {} });
    const onChange = vi.fn<(v: string) => void>();
    const host = mount(() => draw(browser, "/work/docs", onChange));
    const field = q<HTMLInputElement>(host, '[data-setting-field="log"]');
    type(field, "/etc/passwd");
    leave(field);
    await vi.waitFor(() => { expect(host.textContent).toContain(OUTSIDE_WORKSPACE); });
    expect(onChange).not.toHaveBeenCalled();
  });

  it("commits an emptied field as it is, to clear the setting", async () => {
    const onChange = vi.fn<(v: string) => void>();
    const host = mount(() => draw(browserOf({}), "/work/docs", onChange, "logs/a.txt"));
    const field = q<HTMLInputElement>(host, '[data-setting-field="log"]');
    type(field, "");
    leave(field);
    await vi.waitFor(() => { expect(onChange).toHaveBeenCalledWith(""); });
  });

  it("is off when the workspace has no folder", () => {
    const host = mount(() => draw(browserOf({}), null, () => undefined));
    expect(q<HTMLInputElement>(host, '[data-setting-field="log"]').disabled).toBe(true);
  });

  it("shows the error the page gives it", () => {
    const host = mount(() => createComponent(SettingPath, {
      label: "Log file", value: "x", mode: "file", extensions: [], disabled: false, error: "refused by the core",
      browse: { browser: browserOf({}), folder: "/work/docs" }, onChange: () => undefined,
    }));
    expect(host.textContent).toContain("refused by the core");
  });
});

describe("a list of paths", () => {
  const draw = (get: () => string[], set: (v: string[]) => void, browser = browserOf({})) =>
    createComponent(PathList, {
      setting: "roots", title: "Roots", get items() { return get(); }, mode: "folder", extensions: [], disabled: false,
      browse: { browser, folder: "/work/docs" }, onChange: set,
    });

  it("opens an empty field to fill in that changes nothing until a path is committed in it", async () => {
    const browser = browserOf({ "/work/docs/lib": { kind: "folder" } });
    const { host, items } = listed(["src"], (g, s) => draw(g, s, browser));
    const add = () => q<HTMLButtonElement>(host, '[data-list="roots"] > div:last-child [data-action="add-entry"]');
    expect(entries(host)).toEqual(["src"]);
    add().click();
    expect(items()).toEqual(["src"]);
    expect(entries(host)).toEqual(["src", ""]);
    expect(add().disabled).toBe(true);
    const field = q<HTMLInputElement>(host, '[data-entry=""] input');
    type(field, "lib");
    leave(field);
    await vi.waitFor(() => { expect(items()).toEqual(["src", "lib"]); });
    expect(entries(host)).toEqual(["src", "lib"]);
  });

  it("drops the empty entry without saving when it is removed", () => {
    const { host, items } = listed(["src"], draw);
    q(host, '[data-list="roots"] > div:last-child [data-action="add-entry"]').click();
    q(host, '[data-entry=""] [data-action="remove-entry"]').click();
    expect(entries(host)).toEqual(["src"]);
    expect(items()).toEqual(["src"]);
  });

  it("tells the list as it would be while an entry is typed in", () => {
    const onType = vi.fn<(v: string[]) => void>();
    const [get, set] = createSignal(["src"]);
    const host = mount(() => createComponent(PathList, {
      setting: "roots", title: "Roots", get items() { return get(); }, mode: "folder", extensions: [], disabled: false,
      browse: { browser: browserOf({}), folder: "/work/docs" }, onChange: set, onType,
    }));
    type(q<HTMLInputElement>(host, '[data-entry="src"] input'), "sr");
    expect(onType).toHaveBeenLastCalledWith(["sr"]);
    q(host, '[data-list="roots"] > div:last-child [data-action="add-entry"]').click();
    type(q<HTMLInputElement>(host, '[data-entry=""] input'), "n");
    expect(onType).toHaveBeenLastCalledWith(["src", "n"]);
  });

  it("removes an entry", () => {
    const { host, items } = listed(["src", "docs"], draw);
    q(host, '[data-entry="src"] [data-action="remove-entry"]').click();
    expect(items()).toEqual(["docs"]);
  });

  it("names each entry's field by its place and edits that entry alone", async () => {
    const browser = browserOf({ "/work/docs/lib": { kind: "folder" } });
    const { host, items } = listed(["src", "docs"], (g, s) => draw(g, s, browser));
    const second = q<HTMLInputElement>(host, '[data-entry="docs"] input');
    type(second, "lib");
    leave(second);
    await vi.waitFor(() => { expect(items()).toEqual(["src", "lib"]); });
    expect(host.textContent).toContain(st("path.label", { title: "Roots", n: 2 }));
  });
});

describe("a folder of this computer", () => {
  const draw = (onChange: (v: string) => void, extra: { writable?: boolean; value?: string } = {}) =>
    createComponent(SettingFolder, { setting: "repos", label: "Repos", value: extra.value ?? "", writable: extra.writable ?? false, disabled: false, onChange });

  it("keeps the absolute path typed once the machine says it is a folder", async () => {
    handlers.set("fs.stat", (p) => ({ path: p.path, kind: "folder", access: "read" }));
    const onChange = vi.fn<(v: string) => void>();
    const host = mount(() => draw(onChange));
    const field = q<HTMLInputElement>(host, '[data-setting-field="repos"]');
    expect(field.getAttribute("data-scope")).toBe("absolute");
    type(field, "/home/me/repos");
    leave(field);
    await vi.waitFor(() => { expect(onChange).toHaveBeenCalledWith("/home/me/repos"); });
    expect(request).toHaveBeenCalledWith("fs.stat", { path: "/home/me/repos" });
  });

  it("refuses a file in place of a folder", async () => {
    handlers.set("fs.stat", (p) => ({ path: p.path, kind: "file", access: "write" }));
    const onChange = vi.fn<(v: string) => void>();
    const host = mount(() => draw(onChange));
    const field = q<HTMLInputElement>(host, '[data-setting-field="repos"]');
    type(field, "/home/me/file.txt");
    leave(field);
    await vi.waitFor(() => { expect(field.getAttribute("aria-invalid")).toBe("true"); });
    expect(onChange).not.toHaveBeenCalled();
  });

  it("refuses a folder it cannot write when the setting needs to write", async () => {
    handlers.set("fs.stat", (p) => ({ path: p.path, kind: "folder", access: "read" }));
    const onChange = vi.fn<(v: string) => void>();
    const host = mount(() => draw(onChange, { writable: true }));
    const field = q<HTMLInputElement>(host, '[data-setting-field="repos"]');
    type(field, "/home/me/ro");
    leave(field);
    await vi.waitFor(() => { expect(field.getAttribute("aria-invalid")).toBe("true"); });
    expect(onChange).not.toHaveBeenCalled();
  });
});



