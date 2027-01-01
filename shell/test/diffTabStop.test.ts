// @vitest-environment jsdom
// The diff's text is reached from the keyboard (diffEditors.ts), Unified and Split (QA: axe's
// scrollable-region-focusable on the Compare diff): each side's text is a named tab stop inside its
// scroll region, read-only or not, so the keys scroll it.

import { Text } from "@codemirror/state";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { createDiffEditors, type DiffSetup } from "../src/editor/diffEditors";
import { stubLayout } from "./editorMount";

beforeAll(stubLayout);

const live: { destroy(): void }[] = [];
afterEach(() => {
  for (const d of live.splice(0)) d.destroy();
  document.body.innerHTML = "";
});

function mount(layout: "split" | "inline"): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  const setup: DiffSetup = {
    host, layout, a: Text.of(["one", "two"]), b: Text.of(["ONE", "two"]), aDoc: null, bDoc: null, resolve: false, language: [],
    onView: vi.fn(), keys: [], labels: { a: "Your version", b: "On disk" }, onChange: vi.fn(), onDesync: vi.fn(), onUse: vi.fn(), path: "b.txt", ask: null,
  };
  live.push(createDiffEditors(setup));
  return host;
}

const stops = (host: HTMLElement) => [...host.querySelectorAll(".cm-content")].map((el) => [el.getAttribute("tabindex"), el.getAttribute("aria-label")]);

describe("the diff's text from the keyboard", () => {
  it("is one named tab stop in Unified", () => {
    expect(stops(mount("inline"))).toEqual([["0", "On disk"]]);
  });

  it("is a named tab stop on each side in Split", () => {
    expect(stops(mount("split"))).toEqual([["0", "Your version"], ["0", "On disk"]]);
  });
});
