// @vitest-environment jsdom
// A press reads no prop that makes a memo with no owner (QA: "computations created outside a
// `createRoot` or `render` will never be disposed" at each menu item chosen, and while moving
// between the Files, Git and Terminal tabs). Solid compiles a prop written as a condition
// (`disabled={a() || b()}`, `submenu={a ? { open } : undefined}`) to a getter that makes a memo
// each time it is read; read in a click or key handler, that memo has no owner. Button,
// IconButton, MenuItem and VirtualList read such props in their handlers through memos of their own.

import { createComponent, createMemo, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Button, IconButton } from "../src/ui/lib/Button";
import { Menu, MenuItem } from "../src/ui/lib/Menu";
import { VirtualList, type RowInfo } from "../src/ui/lib/VirtualList";
import { MessageMarkdown } from "../src/ui/dock/MessageMarkdown";
import { routeWebLinks } from "../src/state/external";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.restoreAllMocks(); });

const OWNERLESS = "computations created outside";

/** The warnings Solid printed about computations with no owner while `act` ran. */
function ownerless(act: () => void): string[] {
  const warn = vi.spyOn(console, "warn");
  act();
  const said = warn.mock.calls.map((c) => String(c[0])).filter((m) => m.startsWith(OWNERLESS));
  warn.mockRestore();
  return said;
}

/** What Solid compiles `prop={a() || b()}` to: a memo made at each read of the prop. */
const compiledCondition = <T>(value: () => T): T => createMemo(value)();

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(view as () => never, host);
  return host;
}

/** A click the person made, as trustedPress.ts counts one: aimed at the element. */
function click(el: Element): void {
  el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
}

describe("a press on a button whose disabled is a condition", () => {
  it.each(["Button", "IconButton"] as const)("makes no memo without an owner (%s)", (kind) => {
    const [busy] = createSignal(false);
    const presses = vi.fn();
    // Each with its own getter: spreading one object would read it once, as a plain value.
    const host = mount(() => (kind === "Button"
      ? createComponent(Button, { onPress: presses, get disabled() { return compiledCondition(() => busy()) || false; }, get children() { return "Save"; } })
      : createComponent(IconButton, { onPress: presses, icon: "x", label: "Close", get disabled() { return compiledCondition(() => busy()) || false; } })));
    const button = host.querySelector("button");
    if (!button) throw new Error("no button");
    expect(ownerless(() => { click(button); })).toEqual([]);
    expect(presses).toHaveBeenCalledTimes(1);
  });
});

describe("a menu item whose submenu is a condition", () => {
  it("makes no memo without an owner when chosen", () => {
    const [hasSub] = createSignal(false);
    const chosen = vi.fn();
    const closed = vi.fn();
    mount(() => createComponent(Menu, {
      open: true, label: "Actions", at: { x: 0, y: 0 }, onClose: closed,
      get children() {
        return createComponent(MenuItem, {
          label: "Reveal in the Explorer",
          onSelect: chosen,
          get submenu() { return compiledCondition(() => hasSub()) ? { open: false } : undefined; },
        });
      },
    }));
    const item = document.querySelector("[role=menuitem]");
    if (!item) throw new Error("no item");
    expect(ownerless(() => { click(item); })).toEqual([]);
    expect(chosen).toHaveBeenCalledTimes(1);
    expect(closed).toHaveBeenCalledWith("select");
  });
});

// QA f_01MB9T6QFFZ1046Y0RJVJCCAHS: each click on a reply's web link warned once. The link's click
// reads the tree's `draw`, which MessageMarkdown chose by its `streaming` prop, and MessageView
// writes that one as a condition (`last={…}`, through Blocks): a memo with no owner at each click.
describe("a web link in a reply whose streaming is a condition", () => {
  afterEach(() => { routeWebLinks(null); });

  it("makes no memo without an owner when clicked", async () => {
    const opened: string[] = [];
    const [live] = createSignal(false);
    routeWebLinks({ now: () => (href) => { opened.push(href); return Promise.resolve(true); } });
    const host = mount(() => createComponent(MessageMarkdown, {
      text: "see [the page](https://example.com/) please",
      get streaming() { return compiledCondition(() => live()) && true; },
    }));
    const link = await vi.waitFor(() => {
      const a = host.querySelector<HTMLAnchorElement>('a[href="https://example.com/"]');
      if (!a) throw new Error("no link yet");
      return a;
    });
    expect(ownerless(() => { click(link); })).toEqual([]);
    expect(opened).toEqual(["https://example.com/"]);
  });
});

describe("a list whose selection is a condition", () => {
  it("makes no memo without an owner when a key selects a row", () => {
    const [highlight] = createSignal<string | null>(null);
    const info = (index: number): RowInfo => ({ key: `k${String(index)}`, label: `row ${String(index)}`, depth: 0, expanded: null, dim: false, icon: undefined });
    const selected: string[][] = [];
    const host = mount(() => createComponent(VirtualList, {
      label: "Rows", tree: false, count: 3, density: "regular", typeahead: false, focusKey: undefined, scrollTo: undefined, domId: "v",
      get multiselect() { return compiledCondition(() => highlight() !== null) && false; },
      get selected() { return compiledCondition(() => highlight() === null) ? [] : [highlight() ?? ""]; },
      row: info,
      indexOfKey: (key) => Number(key.slice(1)),
      held: () => [0, 1, 2],
      onRange: () => undefined,
      onSelect: (keys) => { selected.push(keys); },
      onFocusKey: () => undefined,
      onActivate: () => undefined,
      onToggle: () => undefined,
      onMenu: () => undefined,
      onTypeaheadMiss: () => undefined,
    }));
    const list = host.querySelector<HTMLElement>("[role=listbox]");
    if (!list) throw new Error("no list");
    list.focus();
    expect(ownerless(() => { list.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true })); })).toEqual([]);
    expect(selected).toEqual([["k2"]]);
  });
});
