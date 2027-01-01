// @vitest-environment jsdom
// The Git family drawn from a view's props (ui/lib/git): a commit list's `select` says whether a
// click or a key made it (a double-click selects once, then activates); a blame is framed and set
// as `ui-diff` is, a tab stop while it overflows; a commit or blame time `Date` cannot hold (a
// plugin sending nanoseconds) is left out at the model, so the row is drawn without a time rather
// than the whole view throwing a RangeError while it draws.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Blame, numberWidth, overflows } from "../src/ui/lib/git/Blame";
import { CommitList } from "../src/ui/lib/git/CommitList";
import { blameRowsOf, commitsOf } from "../src/ui/lib/git/gitModel";

let dispose: (() => void) | undefined;
// jsdom has no `CSS.escape`, which the arrow keys use to find the row to focus.
beforeEach(() => { vi.stubGlobal("CSS", { escape: (s: string) => s }); });
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.unstubAllGlobals(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

/** Now in nanoseconds: far past the ±8.64e15 ms a `Date` holds. */
const NANOS = 1_765_000_000_000 * 1e6;

describe("ui-commit-list's select", () => {
  const commits = commitsOf([{ hash: "aaaaaaa111", subject: "One" }, { hash: "bbbbbbb222", subject: "Two" }]);
  const row = (host: HTMLElement, hash: string) => host.querySelector<HTMLElement>(`[data-hash="${hash}"]`);
  const press = (el: HTMLElement | null, detail: number) => { el?.dispatchEvent(new MouseEvent("click", { bubbles: true, detail })); };

  function drawn() {
    const selects: [string, string][] = [];
    const activates: string[] = [];
    const host = mount(() => createComponent(CommitList, {
      label: "History",
      commits,
      onSelect: (hash: string, via: string) => { selects.push([hash, via]); },
      onActivate: (hash: string) => { activates.push(hash); },
    }));
    return { host, selects, activates };
  }

  it("says a press came from a click and an arrow key from the keyboard", async () => {
    const { host, selects } = drawn();
    press(row(host, "aaaaaaa111"), 1);
    row(host, "aaaaaaa111")?.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    await vi.waitFor(() => { expect(document.activeElement).toBe(row(host, "bbbbbbb222")); });
    row(host, "bbbbbbb222")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true }));
    expect(selects).toEqual([["aaaaaaa111", "click"], ["bbbbbbb222", "key"], ["aaaaaaa111", "key"]]);
    expect(row(host, "aaaaaaa111")?.getAttribute("aria-selected")).toBe("true");
  });

  it("names a row by all it shows, refs and time included, each part apart", () => {
    const at = Date.now() - 5 * 60_000;
    const host = mount(() => createComponent(CommitList, {
      label: "History",
      graph: true,
      commits: commitsOf([{ hash: "ccccccc333", subject: "Fix it", author: "Ada", at, refs: [{ name: "main" }, { name: "v1", kind: "tag" }] }]),
    }));
    const target = row(host, "ccccccc333");
    expect(target?.hasAttribute("aria-label")).toBe(false);
    const time = target?.querySelector("time")?.textContent ?? "";
    expect(time).not.toBe("");
    expect(target?.textContent).toBe(`ccccccc Fix it main v1 Ada ${time}`);
  });

  it("selects once and activates once on a double-click", () => {
    const { host, selects, activates } = drawn();
    const target = row(host, "bbbbbbb222");
    press(target, 1);
    press(target, 2);
    target?.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, detail: 2 }));
    expect(selects).toEqual([["bbbbbbb222", "click"]]);
    expect(activates).toEqual(["bbbbbbb222"]);
  });

  it("selects on the second press of a double-click that lands on another row", () => {
    const { host, selects } = drawn();
    press(row(host, "aaaaaaa111"), 1);
    press(row(host, "bbbbbbb222"), 2);
    expect(selects).toEqual([["aaaaaaa111", "click"], ["bbbbbbb222", "click"]]);
  });

  it("activates on Enter", () => {
    const { host, activates } = drawn();
    row(host, "aaaaaaa111")?.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(activates).toEqual(["aaaaaaa111"]);
  });
});

describe("ui-blame", () => {
  it("is framed as ui-diff, its numbers as wide as the most digits, the column's words in the UI font", () => {
    const text = Array.from({ length: 120 }, (_, i) => `line ${String(i + 1)}`).join("\n");
    const rows = blameRowsOf([{ from: 1, to: 1, hash: "", author: "" }, { from: 2, to: 120, hash: "abcdef1234", author: "Ann", at: 1_765_000_000_000 }]);
    const host = mount(() => createComponent(Blame, { label: "Blame", text, rows }));
    const region = host.querySelector<HTMLElement>("section.ui-blame");
    expect(region?.className).toEqual(expect.stringContaining("rounded-sm border border-border bg-surface"));
    expect(region?.className).toContain("leading-[1.3rem]");
    expect(host.querySelector<HTMLElement>(".ui-blame-number")?.style.getPropertyValue("inline-size")).toBe("calc(3ch + 8px)");
    expect(host.querySelectorAll(".ui-blame-gutter")).toHaveLength(120);
    // Not committed: the words alone, in the UI font, and no button to press.
    const first = host.querySelector('[data-line="1"] button');
    expect(first?.textContent).toBe("Not committed yet");
    expect(first?.querySelector("span")?.className).toContain("font-sans");
    expect(first?.hasAttribute("disabled")).toBe(true);
    const run = host.querySelector('[data-line="2"] button');
    expect(run?.querySelector(".font-mono")?.textContent).toBe("abcdef1");
    const words = run ? [...run.querySelectorAll(".font-sans")] : [];
    expect(words[0]?.textContent).toBe("Ann");
    expect(words).toHaveLength(2);
    // A line inside a run has the column's room, empty.
    expect(host.querySelector('[data-line="3"] .ui-blame-info')?.textContent).toBe("");
  });

  it("is a tab stop only while it overflows, and sends the run pressed", async () => {
    let observed: (() => void) | undefined;
    vi.stubGlobal("ResizeObserver", class { constructor(cb: () => void) { observed = cb; } observe(): void { /* none */ } disconnect(): void { /* none */ } });
    const pressed: [string, number][] = [];
    const rows = blameRowsOf([{ from: 1, to: 2, hash: "abcdef1234", author: "Ann" }]);
    const host = mount(() => createComponent(Blame, { label: "Blame", text: "a\nb\n", rows, onSelect: (hash: string, line: number) => { pressed.push([hash, line]); } }));
    const region = host.querySelector<HTMLElement>("section.ui-blame");
    if (!region) throw new Error("no blame drawn");
    await vi.waitFor(() => { expect(observed).toBeDefined(); });
    expect(region.hasAttribute("tabindex")).toBe(false);
    Object.defineProperties(region, { scrollWidth: { value: 900, configurable: true }, clientWidth: { value: 400, configurable: true } });
    observed?.();
    expect(region.tabIndex).toBe(0);
    Object.defineProperties(region, { scrollWidth: { value: 400, configurable: true } });
    observed?.();
    expect(region.hasAttribute("tabindex")).toBe(false);
    host.querySelector<HTMLButtonElement>('[data-line="1"] button')?.click();
    expect(pressed).toEqual([["abcdef1234", 1]]);
  });

  it("measures width and height alike", () => {
    expect(overflows({ scrollWidth: 100, clientWidth: 100, scrollHeight: 300, clientHeight: 100 })).toBe(true);
    expect(overflows({ scrollWidth: 101, clientWidth: 100, scrollHeight: 100, clientHeight: 100 })).toBe(false);
    expect(numberWidth(7)).toBe("calc(2ch + 8px)");
    expect(numberWidth(12345)).toBe("calc(5ch + 8px)");
  });
});

describe("a git time out of Date's range", () => {
  it("draws the commit without its time", () => {
    const commits = commitsOf([{ hash: "abcdef1234", subject: "Fix", at: NANOS }, { hash: "1234567abc", subject: "Start", at: 1_765_000_000_000 }]);
    const host = mount(() => createComponent(CommitList, { label: "History", commits }));
    expect(host.querySelectorAll("[role=option]")).toHaveLength(2);
    expect(host.querySelector('[data-hash="abcdef1234"] time')).toBeNull();
    expect(host.querySelector('[data-hash="1234567abc"] time')).not.toBeNull();
  });

  it("draws the blame run without its time", () => {
    const rows = blameRowsOf([{ from: 1, to: 2, hash: "abcdef1234", author: "Ann", at: -NANOS }]);
    const host = mount(() => createComponent(Blame, { label: "Blame", text: "a\nb\n", rows }));
    expect(host.querySelectorAll("[data-line]")).toHaveLength(2);
    expect(host.querySelector("time")).toBeNull();
    expect(host.querySelector("button")?.textContent).toContain("Ann");
  });
});
