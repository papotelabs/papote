// @vitest-environment jsdom
// Data and copy components, drawn: a findings group the person folded stays folded when the view
// sends its groups again (new objects, same keys); a copy that rejects shows its failure and calls
// `onError`, as one that answers a failure does, rather than failing unseen.

import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import type { FindingGroup } from "@papote/plugin";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CopyButton } from "../src/ui/lib/copy/Copy";
import type { CopyFailure } from "../src/ui/lib/copy/copyModel";
import { Findings } from "../src/ui/lib/data/DataDisplay";
import { settle } from "./fakes";

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => draw() as Element, host);
  return host;
}

describe("a findings group the person folded", () => {
  const groupsOf = (): FindingGroup[] => [
    { key: "a", label: "a.ts", items: [{ key: "1", severity: "error", message: "broken", location: { path: "a.ts", line: 1234, column: 5 } }] },
    { key: "b", label: "b.ts", items: [{ key: "2", severity: "warning", message: "odd" }] },
  ];

  it("stays folded when the view sends the groups again", () => {
    const [groups, setGroups] = createSignal(groupsOf());
    const host = mount(() => createComponent(Findings, { label: "Problems", get groups() { return groups(); }, onOpen: () => undefined }));
    const group = (key: string) => host.querySelector<HTMLDetailsElement>(`details[data-group="${key}"]`);
    const a = group("a");
    if (!a) throw new Error("no group a");
    a.open = false;
    setGroups(groupsOf());
    expect(group("a")).toBe(a);
    expect(group("a")?.open).toBe(false);
    expect(group("b")?.open).toBe(true);
  });

  it("writes a location's line and column as they are, and opens it by its group's key", () => {
    const onOpen = vi.fn<(key: string, group: string) => void>();
    const host = mount(() => createComponent(Findings, { label: "Problems", groups: groupsOf(), onOpen }));
    const button = host.querySelector("button");
    expect(button?.textContent).toBe("a.ts:1234:5");
    button?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(onOpen.mock.calls).toEqual([["1", "a"]]);
  });
});

describe("a copy that rejects", () => {
  it("is a clipboard failure: shown on the button and given to onError", async () => {
    const onError = vi.fn<(failure: CopyFailure) => void>();
    const host = mount(() => createComponent(CopyButton, {
      text: "secret-free text",
      copy: () => Promise.reject(new Error("denied")),
      onError,
    }));
    const button = host.querySelector("button");
    if (!button) throw new Error("no button");
    button.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await settle();
    expect(onError.mock.calls.map(([f]) => f.code)).toEqual(["clipboard-failed"]);
    expect(host.querySelector("output")?.textContent).not.toBe("");
  });

  it("starts the copy inside the click, not in a later tick", () => {
    const copy = vi.fn<() => Promise<CopyFailure | null>>(() => Promise.resolve(null));
    const host = mount(() => createComponent(CopyButton, { text: "x", copy }));
    host.querySelector("button")?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(copy).toHaveBeenCalledTimes(1);
  });

  it("a copy that throws at once is one too", async () => {
    const onError = vi.fn<(failure: CopyFailure) => void>();
    const host = mount(() => createComponent(CopyButton, {
      text: "x",
      copy: () => { throw new Error("no clipboard"); },
      onError,
    }));
    host.querySelector("button")?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
    await settle();
    expect(onError.mock.calls.map(([f]) => f.code)).toEqual(["clipboard-failed"]);
  });
});
