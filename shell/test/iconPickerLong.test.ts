// @vitest-environment jsdom
// The icon picker (ui/lib/IconPicker.tsx, iconPickerModel.ts): a short list drawn as before; the
// whole library, or a long list, with a search over names, labels and Lucide's tags, a count, an
// empty state, a grid drawn in batches that grows as it scrolls, the chosen icon first when it
// would be out of sight, and one tab stop moved by the arrows, Home and End.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { COMMON_ICONS } from "@papote/plugin";
import { fill } from "../src/state/catalog";
import { FORM_EN } from "../src/ui/lib/formStrings";
import { IconPicker } from "../src/ui/lib/IconPicker";
import { BATCH, LONG_LIST, PIN_AFTER, matchIcons, pinChosen, searchText, targetStop } from "../src/ui/lib/iconPickerModel";
import { lucideDrawings, lucideTags } from "../src/ui/lib/lucide/library";

const MANY = Array.from({ length: 300 }, (_, i) => `icon-${String(i).padStart(3, "0")}`);
const LIBRARY = JSON.stringify({ version: "0", icons: Object.fromEntries([...COMMON_ICONS, ...MANY].map((n) => [n, ["M1 1"]])), aliases: {} });
const TAGS = JSON.stringify({ version: "0", tags: { "icon-007": "dwelling,shelter" } });

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  lucideDrawings.reset();
  lucideTags.reset();
});

function mount(props: { icons?: string[]; value: string; labels?: Record<string, string> }) {
  const host = document.createElement("div");
  document.body.append(host);
  const [value, setValue] = createSignal(props.value);
  const onChange = vi.fn((name: string) => { setValue(name); });
  dispose = render(() => createComponent(IconPicker, {
    label: "Icon",
    get value() { return value(); },
    icons: props.icons,
    labels: props.labels ?? {},
    onChange,
  }), host);
  return { host, onChange, value };
}
const radios = (host: HTMLElement) => [...host.querySelectorAll<HTMLButtonElement>("[role=radio]")];
const names = (host: HTMLElement) => radios(host).map((r) => r.dataset.iconName);
const search = (host: HTMLElement) => host.querySelector<HTMLInputElement>("input");
const count = (host: HTMLElement) => host.querySelector('[data-part="icon-count"]')?.textContent;
const type = (input: HTMLInputElement, text: string) => {
  input.value = text;
  input.dispatchEvent(new InputEvent("input", { bubbles: true }));
};
const press = (host: HTMLElement, key: string) => {
  host.querySelector("[role=radiogroup]")?.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
};
function useLibrary() {
  lucideDrawings.reset(() => Promise.resolve(LIBRARY));
  lucideTags.reset(() => Promise.resolve(TAGS));
}

describe("the picker's rules", () => {
  it("moves the stop with the arrows, Home and End, wrapping", () => {
    expect(targetStop("ArrowRight", 4, 5)).toBe(0);
    expect(targetStop("ArrowUp", 0, 5)).toBe(4);
    expect(targetStop("Home", 3, 5)).toBe(0);
    expect(targetStop("End", 0, 5)).toBe(4);
    expect(targetStop("a", 0, 5)).toBeNull();
  });

  it("puts a chosen icon first only when it would be far down", () => {
    expect(pinChosen(MANY, "icon-001")).toEqual(MANY);
    expect(pinChosen(MANY, "")).toEqual(MANY);
    const far = pinChosen(MANY, `icon-${String(PIN_AFTER + 5).padStart(3, "0")}`);
    expect(far[0]).toBe("icon-035");
    expect(far).toHaveLength(MANY.length);
    expect(pinChosen(["a"], "z")).toEqual(["z", "a"]);
  });

  it("keeps the names whose name, label or tags hold every word", () => {
    const text = (n: string) => searchText(n, n === "bot" ? "Robot" : undefined, n === "house" ? "home,dwelling" : undefined);
    expect(matchIcons(["bot", "house", "git-branch"], "  ", text)).toEqual(["bot", "house", "git-branch"]);
    expect(matchIcons(["bot", "house", "git-branch"], "ROBOT", text)).toEqual(["bot"]);
    expect(matchIcons(["bot", "house", "git-branch"], "dwell", text)).toEqual(["house"]);
    expect(matchIcons(["bot", "house", "git-branch"], "git branch", text)).toEqual(["git-branch"]);
    expect(matchIcons(["bot", "house", "git-branch"], "git zzz", text)).toEqual([]);
  });
});

describe("a short list", () => {
  it("is a plain grid with no search, the chosen icon it does not list first", () => {
    const { host } = mount({ icons: ["bot", "bell"], value: "star", labels: { bot: "Robot" } });
    expect(search(host)).toBeNull();
    expect(count(host)).toBeUndefined();
    expect(names(host)).toEqual(["star", "bot", "bell"]);
    expect(radios(host)[1]?.getAttribute("aria-label")).toBe("Robot");
    expect(radios(host).map((r) => r.tabIndex)).toEqual([0, -1, -1]);
  });
});

describe("the whole library", () => {
  it("opens on the common icons with its search field, then offers every icon in batches", async () => {
    useLibrary();
    const { host } = mount({ value: "house" });
    expect(search(host)?.getAttribute("aria-label") ?? search(host)?.placeholder).toBe(FORM_EN.searchIcons);
    expect(names(host)).toEqual([...COMMON_ICONS]);
    const all = COMMON_ICONS.length + MANY.length;
    await vi.waitFor(() => { expect(count(host)).toBe(fill(FORM_EN.iconCount, { count: all })); });
    expect(radios(host)).toHaveLength(BATCH);
    expect(radios(host).find((r) => r.getAttribute("aria-checked") === "true")?.dataset.iconName).toBe("house");
    const grid = host.querySelector<HTMLElement>("[role=radiogroup]");
    grid?.dispatchEvent(new Event("scroll"));
    expect(radios(host)).toHaveLength(2 * BATCH);
  });

  it("searches names and tags, says how many, and says when nothing matches", async () => {
    useLibrary();
    const { host } = mount({ value: "" });
    await vi.waitFor(() => { expect(names(host)).toContain("icon-007"); });
    const input = search(host);
    if (!input) throw new Error("no search field");
    type(input, "icon-01");
    expect(names(host)).toEqual(MANY.filter((n) => n.startsWith("icon-01")));
    expect(count(host)).toBe(fill(FORM_EN.iconCount, { count: 10 }));
    await vi.waitFor(() => { type(input, "shelter"); expect(names(host)).toEqual(["icon-007"]); });
    expect(count(host)).toBe(FORM_EN.iconCountOne);
    type(input, "zzz");
    expect(names(host)).toEqual([]);
    expect(count(host)).toBe(FORM_EN.noMatch);
  });

  it("opens with a chosen icon far down the list first, and a choice moves nothing", async () => {
    useLibrary();
    const { host, onChange } = mount({ value: "icon-250" });
    await vi.waitFor(() => { expect(radios(host)).toHaveLength(BATCH); });
    expect(names(host)[0]).toBe("icon-250");
    expect(radios(host)[0]?.tabIndex).toBe(0);
    radios(host)[5]?.click();
    expect(onChange).toHaveBeenLastCalledWith(names(host)[5]);
    expect(names(host)[0]).toBe("icon-250");
  });

  it("moves the choice with End and Home over every icon, drawing as far as needed", async () => {
    useLibrary();
    const { host, value } = mount({ value: "house" });
    await vi.waitFor(() => { expect(radios(host)).toHaveLength(BATCH); });
    press(host, "End");
    expect(value()).toBe("icon-299");
    expect(radios(host)).toHaveLength(COMMON_ICONS.length + MANY.length);
    await vi.waitFor(() => { expect(document.activeElement?.getAttribute("data-icon-name")).toBe("icon-299"); });
    press(host, "Home");
    expect(value()).toBe(COMMON_ICONS[0]);
    press(host, "ArrowLeft");
    expect(value()).toBe("icon-299");
  });

  it("is long for a view's list past LONG_LIST too", () => {
    const { host } = mount({ icons: MANY.slice(0, LONG_LIST + 1), value: "icon-000" });
    expect(search(host)).not.toBeNull();
    expect(names(host)).toHaveLength(LONG_LIST + 1);
  });
});
